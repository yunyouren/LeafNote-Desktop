import io
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
import zipfile
import leaf


class CreatorTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.file = self.folder / '主题.json'

    def write(self, data):
        self.file.write_text(json.dumps(dict(name='测试', **data)), encoding='utf8')

    def test_mixer(self):
        self.write({'base': '夜海', 'components': {'frame': '素笺', 'typography': '手记'},
                    'typography': {'size': 22}})
        origins = {}
        mixed, _, _ = leaf.compile_theme(self.file, origins=origins)
        self.assertEqual(mixed['size'], 22)
        self.assertEqual(origins['typography.size'], 'source')
        self.assertEqual(origins['window.padding'], '素笺')
        self.assertEqual(origins['window.shape'], '夜海')
        self.assertEqual(origins['typography.font'], '手记')
        self.write({'components': {'unknown': '素笺'}})
        with self.assertRaises(ValueError):
            leaf.compile_theme(self.file)
        self.write({'components': {'shadow': 'missing'}})
        with self.assertRaises(ValueError):
            leaf.compile_theme(self.file)

    def test_part_groups(self):
        keys = [key for group in leaf.COMPONENTS.values() for key in group]
        style, assets, meta = leaf.compile_theme(leaf.ROOT/'assets/旅行信纸.json')
        self.assertEqual(sorted(style), sorted(keys))
        self.assertEqual(len(leaf.COMPONENTS), 10)
        self.write({'base': '夜海'})
        base = leaf.compile_theme(self.file)[0]
        target = self.folder/'test.leafpart'
        for group, fields in leaf.COMPONENTS.items():
            target.write_bytes(leaf.bundle(style, assets, meta, group))
            result, files, _ = leaf.compile_theme(self.file, [target])
            self.assertEqual(result, dict(base, **{key: style[key] for key in fields}))
            self.assertEqual(files, assets if group == 'decoration' else {})
            self.assertNotIn('旅行信纸'.encode(), target.read_bytes())

    def test_part_cli(self):
        target = self.folder/'test.leafpart'
        result = self.cli('component', leaf.ROOT/'assets/旅行信纸.json', '--group',
                          'decoration', '-o', target)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.cli('validate', target).returncode, 0)
        dest = self.folder/'unpacked'
        unpack = self.cli('unpack', target, '-o', dest)
        self.assertEqual(unpack.returncode, 0, unpack.stderr)
        self.assertNotEqual(self.cli('unpack', target, '-o', dest).returncode, 0)
        self.write({'base': '夜海'})
        self.assertEqual(leaf.compile_theme(self.file, [dest/'part.json']),
                         leaf.compile_theme(self.file, [target]))

    def test_part_rejects_extra_fields_and_files(self):
        target = self.folder/'test.leafpart'
        for fields, extra in [({'depth': 3}, False), ({'depth': 1, 'bg': 0}, False),
                              ({'depth': 1}, True), ({}, False)]:
            with zipfile.ZipFile(target, 'w') as z:
                z.writestr('manifest.json', leaf.dump(dict(format='leafpart', version=1, component='shadow')))
                z.writestr('style.json', leaf.dump(fields))
                if extra:
                    z.writestr('../other', b'bad')
            with self.assertRaises(ValueError):
                leaf.read_component(target)

    def test_inspect(self):
        self.write({'background': {'color': '#FAFAFA'}, 'typography': {'color': '#FFFFFF'}})
        result = json.loads(self.cli('inspect', self.file).stdout)
        self.assertTrue(result['warnings'])
        self.assertLess(result['bodyContrast'], 1.1)
        self.assertEqual(len(json.loads(self.cli('describe').stdout)['components']), 10)
        self.write({'typography': {'size': 100}})
        failure = self.cli('inspect', self.file)
        self.assertNotEqual(failure.returncode, 0)
        self.assertIn('typography.size', json.loads(failure.stderr)['error'])

    def test_gallery(self):
        leaf.Draft202012Validator.check_schema(leaf.SCHEMA)
        gallery = {}
        for name in leaf.PROPS['base']['enum']:
            style, assets, metadata = leaf.compile_theme(leaf.EXAMPLES / (name + '.json'))
            self.assertFalse(assets)
            self.assertEqual(name, metadata['name'])
            gallery[name] = style
        self.assertEqual(len(gallery), 12)
        snapshot = leaf.ROOT.parent / 'gallery.json'
        if snapshot.exists():
            self.assertEqual(leaf.dump(gallery), snapshot.read_bytes())

    def test_density(self):
        for n,key in enumerate(('compact','standard','relaxed')):
            self.write(dict(typography={'density': key}))
            self.assertEqual(leaf.compile_theme(self.file)[0]['density'], n)
        self.write(dict(typography={'density':'unknown'}))
        with self.assertRaises(ValueError):
            leaf.compile_theme(self.file)

    def test_layouts(self):
        leaf.Draft202012Validator.check_schema(leaf.LAYOUT_SCHEMA)
        for path in (leaf.ROOT/'assets/layouts').glob('*.leaflayout'):
            form = leaf.layout(path)
            self.assertEqual(form['name'], path.stem)
        invalid = leaf.layout(leaf.ROOT/'assets/layouts/康奈尔.leaflayout')
        invalid['root']['first']['second']['text'] = 'personal'
        self.file.write_bytes(leaf.dump(invalid))
        with self.assertRaisesRegex(ValueError, r'\$\.root\.first\.second.*text'):
            leaf.layout(self.file)
        invalid = leaf.layout(leaf.ROOT/'assets/layouts/文献阅读.leaflayout')
        invalid['root']['first']['first']['look']['fill'] = '#B3C49C\n'
        self.file.write_bytes(leaf.dump(invalid))
        with self.assertRaisesRegex(ValueError, r'\$\.root\.first\.first\.look\.fill'):
            leaf.layout(self.file)

    def cli(self, *args):
        return subprocess.run([leaf.sys.executable, leaf.HERE / 'leaf.py', *args],
                              cwd=self.folder, capture_output=True, text=True,
                              encoding='utf-8', env=dict(os.environ, PYTHONUTF8='1'))

    def test_validate_pair(self):
        self.write(dict(base='素笺'))
        template = self.folder / '双栏.leaflayout'
        sample = leaf.ROOT / 'assets/layouts/文献阅读.leaflayout'
        template.write_bytes(sample.read_bytes())
        result = self.cli('validate', self.file, '--layout', template)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn('通过 · 测试', result.stdout)
        self.assertIn('版式通过 · 文献阅读', result.stdout)
        template.write_bytes(leaf.dump({'name': '缺少结构', 'version': 1}))
        result = self.cli('validate', self.file, '--layout', template)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn('root', result.stderr)
        self.assertEqual(result.stdout, '')

    @unittest.skipUnless(leaf.sys.platform == 'win32', 'Windows only')
    def test_make_pair(self):
        self.write(dict(base='素笺'))
        template = leaf.ROOT / 'assets/layouts/文献阅读.leaflayout'
        result = self.cli('make', self.file, '--layout', template)
        self.assertEqual(result.returncode, 0, result.stderr)
        dest = self.file.with_suffix('.build')
        self.assertEqual({p.name for p in dest.iterdir()},
                         {'markdown.png', 'todo.png', 'headings.png', 'layout.png',
                          '主题.leafstyle', template.name})
        self.assertEqual(leaf.layout(dest / template.name), leaf.layout(template))
        with leaf.Image.open(dest / 'layout.png') as image:
            self.assertEqual(image.size, (650, 450))
        with zipfile.ZipFile(dest / '主题.leafstyle') as package:
            self.assertEqual(set(package.namelist()), {'manifest.json', 'style.json'})
        self.assertNotEqual(self.cli('make', self.file, '--layout', template).returncode, 0)

    @unittest.skipUnless(leaf.sys.platform == 'win32', 'Windows only')
    def test_layout_preview(self):
        s, a, _ = leaf.compile_theme(leaf.EXAMPLES/'夜海.json')
        for path in (leaf.ROOT/'assets/layouts').glob('*.leaflayout'):
            png = leaf.preview(s, a, 'markdown', 96, path)
            with leaf.Image.open(io.BytesIO(png)) as image:
                self.assertEqual(image.size, (520, 360))
                self.assertIsNotNone(image.getbbox())

    def test_layers(self):
        self.write(dict(base='拾光', typography={'size': 20}))
        style, _, _ = leaf.compile_theme(self.file, [leaf.ROOT / 'assets/parts/手账.json'])
        self.assertEqual((style['layout'], style['sticker'], style['size']), (2, 1, 20))

    def test_bad_fields(self):
        for data in [dict(extra=True), dict(sticker={'size': 999}),
                     dict(title={'size': True}), dict(markdown={'headingBold': [True]}),
                     dict(typography={'color': '#FFF'}), dict(background={'type': 'image'}),
                     dict(sticker={'type': 'image', 'src': '../outside.png'}),
                     dict(sticker={'type': 'image', 'src': 'C:/outside.png'})]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                self.write(data)
                leaf.compile_theme(self.file)
        self.file.write_text('{"name":"A","name":"B"}')
        with self.assertRaises(ValueError):
            leaf.read(self.file)

    def test_invalid_photo(self):
        self.write(dict(sticker={'type': 'image', 'src': 'photo.png'}))
        (self.folder / 'photo.png').write_text('broken')
        with self.assertRaises(OSError):
            leaf.compile_theme(self.file)

    def test_package(self):
        data = leaf.bundle(*leaf.compile_theme(leaf.ROOT / 'assets/旅行信纸.json'))
        with zipfile.ZipFile(io.BytesIO(data)) as z:
            self.assertIsNone(z.testzip())
            self.assertEqual(set(z.namelist()), {'manifest.json', 'style.json',
                                                'assets/cover', 'assets/sticker_file'})
            self.assertEqual(json.loads(z.read('manifest.json'))['version'], 1)
            self.assertEqual(json.loads(z.read('style.json'))['cover'], 'assets/cover')

    @unittest.skipUnless(leaf.sys.platform == 'win32', 'Windows only')
    def test_renderer(self):
        s, a, _ = leaf.compile_theme(leaf.ROOT / 'assets/旅行信纸.json')
        for mode, dpi in [('markdown', 120), ('headings', 144), ('todo', 96)]:
            png = leaf.preview(s, a, mode, dpi)
            with leaf.Image.open(io.BytesIO(png)) as image:
                self.assertEqual(image.size, (326 * dpi // 96, 338 * dpi // 96))
                self.assertIsNotNone(image.getbbox())


if __name__ == '__main__':
    unittest.main()
