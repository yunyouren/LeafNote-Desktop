"""轻笺主题、组件与版式创作工具。"""
import argparse
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import zipfile

from jsonschema import Draft202012Validator
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
EXAMPLES = ROOT / 'assets/examples'
SCHEMA = json.loads((ROOT / 'references/theme.schema.json').read_text(encoding='utf8'))
VALIDATOR = Draft202012Validator(SCHEMA)
LAYOUT_SCHEMA = json.loads((ROOT / 'references/layout.schema.json').read_text(encoding='utf8'))
LAYOUT_VALIDATOR = Draft202012Validator(LAYOUT_SCHEMA)
PROPS = SCHEMA['properties']
GROUPS = {k: v['properties'] for k, v in PROPS.items() if 'properties' in v}
FILES = ('image', 'cover', 'sticker_file')


def component_for(group, key):
    if group == 'window':
        return {'shadow': 'shadow', 'shape': 'decoration'}.get(key, 'frame')
    if group in ('layout', 'sticker'):
        return 'decoration'
    if group == 'markdown':
        return 'headings' if key.startswith('heading') else 'inline'
    return group


COMPONENTS = {name: {} for name in PROPS['components']['propertyNames']['enum']}
for group, fields in GROUPS.items():
    for key, spec in fields.items():
        COMPONENTS[component_for(group, key)][spec['x-field']] = (group, key, spec)


def unique(pairs):
    obj = {}
    for k, v in pairs:
        if k in obj:
            raise ValueError(f'重复字段 {k}')
        obj[k] = v
    return obj


def read(path):
    if path.stat().st_size > 65536:
        raise ValueError(f'{path} 超过 64 KiB')
    obj = json.loads(path.read_text(encoding='utf-8-sig'), object_pairs_hook=unique)
    error = next(VALIDATOR.iter_errors(obj), None)
    if error:
        raise ValueError(f'{path} {error.json_path} {error.message}')
    return obj


def encode(spec, value):
    if spec['type'] == 'array':
        return [encode(spec['items'], item) for item in value]
    if 'enum' in spec:
        return spec['enum'].index(value)
    if spec['type'] == 'integer':
        return int(value)
    if spec.get('pattern', '').startswith(('^#', '^(#')):
        return 16777216 if value == 'auto' else int(value[1:], 16)
    return value


def photo(folder, name):
    if any(part in ('', '.', '..') or part.endswith((' ', '.')) for part in name.split('/')):
        raise ValueError(f'图片须使用主题目录内的相对路径 {name}')
    path = (folder / name).resolve(strict=True)
    if not path.is_relative_to(folder) or not path.is_file():
        raise ValueError(f'图片在主题目录外 {name}')
    if path.stat().st_size > 16 * 1024**2:
        raise ValueError(f'图片超过 16 MiB {name}')
    data = path.read_bytes()
    return checked_image(data)


def checked_image(data):
    with Image.open(io.BytesIO(data), formats=['PNG', 'JPEG', 'BMP']) as im:
        if im.width * im.height > 64000000:
            raise ValueError('图片超过 6400 万像素')
        im.load()
    return data


def decode(spec, value):
    # Convert runtime values back to Creator values for schema validation.
    if spec['type'] == 'integer' and type(value) is not int and 'enum' not in spec:
        raise ValueError('组件数值必须为整数')
    if spec['type'] == 'array':
        if not isinstance(value, list) or len(value) != 6:
            raise ValueError('标题层级必须有 6 项')
        return [decode(spec['items'], v) for v in value]
    if 'enum' in spec:
        if type(value) is not int or not 0 <= value < len(spec['enum']):
            raise ValueError('组件枚举无效')
        return spec['enum'][value]
    if spec.get('pattern', '').startswith(('^#', '^(#')):
        if type(value) is not int or not 0 <= value <= 16777216:
            raise ValueError('组件颜色无效')
        return 'auto' if value == 16777216 else f'#{value:06X}'
    return value


def read_component(path):
    if path.stat().st_size > 52 * 1024**2:
        raise ValueError('组件包过大')
    with zipfile.ZipFile(path) as z:
        def entry(name, limit):
            if name not in z.namelist() or z.getinfo(name).file_size > limit:
                raise ValueError(f'组件条目缺失或过大 {name}')
            return z.read(name)

        manifest = json.loads(entry('manifest.json', 4096), object_pairs_hook=unique)
        if not isinstance(manifest, dict) or manifest.get('format') != 'leafpart' or type(
                manifest.get('version')) is not int or manifest['version'] != 1:
            raise ValueError('不支持的组件包版本')
        name = manifest.get('component')
        if not isinstance(name, str) or name not in COMPONENTS:
            raise ValueError('未知组件组')
        values = json.loads(entry('style.json', 65536), object_pairs_hook=unique)
        if not isinstance(values, dict) or values.keys() != COMPONENTS[name].keys():
            raise ValueError(f'{name} 组件字段不完整或包含其他组')
        result, images = {'name': name}, {}
        for raw, (group, key, spec) in COMPONENTS[name].items():
            value = values[raw]
            if raw in FILES and value:
                if value != 'assets/' + raw:
                    raise ValueError('组件不能引用外部图片')
                images[raw] = checked_image(entry(value, 16 * 1024**2))
                with Image.open(io.BytesIO(images[raw])) as image:
                    value = raw + {'JPEG': '.jpg', 'PNG': '.png', 'BMP': '.bmp'}[image.format]
            result.setdefault(group, {})[key] = decode(spec, value)
        expected = ['manifest.json', 'style.json'] + ['assets/' + k for k in images]
        if sorted(z.namelist()) != sorted(expected):
            raise ValueError('组件包含额外或重复条目')
        error = next(VALIDATOR.iter_errors(result), None)
        if error:
            raise ValueError(f'{error.json_path} {error.message}')
        for raw, active in [('image', values.get('kind') == 4),
                            ('cover', values.get('layout') in (2, 3)),
                            ('sticker_file', values.get('sticker') == 3)]:
            if (raw in images and not active) or (active and raw != 'cover' and raw not in images):
                raise ValueError(f'组件图片与类型不一致 {raw}')
        return images, result


def preset_layer(component, name):
    doc = read(EXAMPLES / (name + '.json'))
    result = {}
    for group, key, spec in COMPONENTS[component].values():
        result.setdefault(group, {})[key] = doc.get(group, {}).get(key, spec['default'])
    return result


def compile_theme(path, parts=(), *, origins=None):
    doc = read(path)
    layers = []
    if 'base' in doc:
        layers.append((EXAMPLES, read(EXAMPLES / (doc['base'] + '.json'))))
    for component, name in doc.get('components', {}).items():
        layers.append((EXAMPLES, preset_layer(component, name)))
    layers.append((path.resolve().parent, doc))
    for part in parts:
        if part.suffix.lower() == '.leafpart':
            layers.append(read_component(part))
        else:
            overlay = read(part)
            if 'base' in overlay or 'components' in overlay:
                raise ValueError('混搭片段不能指定 base 或 components')
            layers.append((part.resolve().parent, overlay))
    labels = ([doc['base']] if 'base' in doc else []) + list(doc.get('components', {}).values())
    labels += ['source'] + [f'part[{i}]' for i in range(len(parts))]

    style, images = {}, {}
    for group, fields in GROUPS.items():
        for key, spec in fields.items():
            raw = spec['x-field']
            source, value = None, spec['default']
            if origins is not None:
                origins[f'{group}.{key}'] = doc.get('base', 'default')
            for label, (folder, layer) in zip(labels, layers):
                if key in layer.get(group, {}):
                    source, value = folder, layer[group][key]
                    if origins is not None:
                        origins[f'{group}.{key}'] = label
            style[raw] = encode(spec, value)
            if raw in FILES and value:
                images[raw] = (source, value)

    active = {'image': style['kind'] == 4, 'cover': style['layout'] in (2, 3),
              'sticker_file': style['sticker'] == 3}
    assets = {}
    for key, enabled in active.items():
        if key in images:
            if not enabled:
                raise ValueError(f'{key} 未启用，请检查对应的 type 或清空路径')
            folder, name = images[key]
            assets[key] = folder[key] if isinstance(folder, dict) else photo(folder, name)
            style[key] = 'assets/' + key
        elif enabled and key != 'cover':
            raise ValueError('缺少 ' + ('background.image' if key == 'image' else 'sticker.src'))
    meta = {k: doc[k] for k in ('name', 'author', 'version') if k in doc}
    return style, assets, meta


def dump(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(',', ':'), allow_nan=False).encode()


def bundle(style, assets, meta, component=None):
    manifest = dict(format='leafstyle', version=1, theme=meta)
    if component:
        manifest = dict(format='leafpart', version=1, component=component)
        style = {k: style[k] for k in COMPONENTS[component]}
        assets = {k: v for k, v in assets.items() if k in style}
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, 'w', zipfile.ZIP_DEFLATED) as z:
        z.writestr('manifest.json', dump(manifest))
        z.writestr('style.json', dump(style))
        for key, data in assets.items():
            z.writestr('assets/' + key, data)
    return buf.getvalue()


def layout(path):
    if path.stat().st_size > 32768:
        raise ValueError(f'{path} 版式超过 32 KiB')
    doc = json.loads(path.read_text(encoding='utf-8-sig'), object_pairs_hook=unique)

    def field_error(error):
        if error.validator == 'oneOf' and isinstance(error.instance, dict):
            branch = {'cell': 0, 'split': 1}.get(str(error.instance.get('type')))
            for child in error.context:
                if child.schema_path[0] == branch:
                    return field_error(child)
        return error

    error = next(LAYOUT_VALIDATOR.iter_errors(doc), None)
    if error:
        detail = field_error(error)
        raise ValueError(f'{path} {detail.json_path} {detail.message}')

    def clean(value):
        if not isinstance(value, dict):
            return
        for key, field in value.items():
            if key in ('name', 'title') and isinstance(field, str):
                if not field.strip() or any(ord(c) < 32 or 127 <= ord(c) <= 159 for c in field):
                    raise ValueError('标题或名称含控制符或为空')
            clean(field)
    clean(doc)
    def count(node, depth=0):
        if depth > 6:
            raise ValueError('最多 6 层分隔')
        if node['type'] == 'cell':
            size = node.get('look', {}).get('font', {}).get('size', 16)
            if type(size) is not int:
                raise ValueError('字号必须为整数')
            return 1
        if type(node['ratio']) is not int:
            raise ValueError('ratio 必须为整数')
        return count(node['first'], depth+1) + count(node['second'], depth+1)
    if type(doc['version']) is not int or count(doc['root']) > 12:
        raise ValueError('版本号应为整数 1，最多 12 个分区')
    return doc


def preview(style, assets, mode, dpi, template=None):
    exe = HERE / 'preview.exe'
    if sys.platform != 'win32' or not exe.is_file():
        raise ValueError('预览需要 Windows 和工具包附带的 scripts/preview.exe')
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        config = style.copy()
        for key, data in assets.items():
            path = folder / (key + '.img')
            path.write_bytes(data)
            config[key] = str(path)
        source, frame = folder / 'style.json', folder / 'frame.bin'
        source.write_bytes(dump(config))
        cmd = [exe, source, frame, str({'markdown': 4, 'todo': 5, 'headings': 6}[mode]), str(dpi)]
        if template is not None:
            form = folder / 'sample.leaflayout'
            form.write_bytes(dump(layout(template) if isinstance(template, Path) else template))
            cmd.append(form)
        subprocess.run(cmd, check=True, timeout=20, cwd=folder)
        data = frame.read_bytes()
        w, h, ok = struct.unpack_from('<III', data)
        if not ok or len(data) != 12 + w * h * 4:
            raise ValueError('渲染失败，请检查图片')
        image = Image.frombytes('RGBa', (w, h), data[12:], 'raw', 'BGRa').convert('RGBA')
        buf = io.BytesIO()
        image.save(buf, 'PNG')
        return buf.getvalue()


def audit(style, origins):
    def luminance(color):
        channels = [(color >> shift & 255) / 255 for shift in (16, 8, 0)]
        linear = [c / 12.92 if c <= .04045 else ((c + .055) / 1.055)**2.4 for c in channels]
        return sum(w * c for w, c in zip((.2126, .7152, .0722), linear))

    result = {'origins': origins, 'warnings': [], 'bodyContrast': None}
    if style['kind'] != 0 or style['opacity'] != 100:
        result['warnings'].append('背景非不透明纯色，请在深浅底图上检查正文可读性')
    else:
        a, b = sorted(luminance(style[key]) for key in ('ink', 'bg'))
        ratio = (b + .05) / (a + .05)
        result['bodyContrast'] = round(ratio, 2)
        if ratio < 4.5:
            result['warnings'].append('typography.color 与 background.color 对比度低于 4.5')
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest='action', required=True)
    help_text = {
        'validate': '校验创作 JSON、.leafpart 或 .leaflayout，也可同时校验一套搭配',
        'preview': '用原生渲染器输出 PNG',
        'pack': '将创作 JSON 打包为 .leafstyle',
        'catalog': '生成内置主题索引',
        'unpack': '将 .leafpart 还原为可编辑的 JSON 片段和素材',
        'describe': '以 JSON 列出组件、可用预设和字段',
        'inspect': '以 JSON 报告字段来源、正文对比度和警告',
        'component': '将指定组导出为 .leafpart',
        'make': '生成 .leafstyle 和三种预览，可附版式与组合预览',
    }
    for action in help_text:
        p = sub.add_parser(action, help=help_text[action])
        if action == 'unpack':
            p.add_argument('source', type=Path)
            p.add_argument('-o', '--output', type=Path, required=True, help='新目录')
            continue
        if action == 'component':
            p.add_argument('--group', choices=COMPONENTS, required=True)
        if action not in ('catalog', 'describe'):
            p.add_argument('source', type=Path)
            p.add_argument('--part', type=Path, action='append', default=[],
                           help='叠加创作片段，可重复，后指定的片段优先')
        if action not in ('validate', 'make', 'describe', 'inspect'):
            p.add_argument('-o', '--output', type=Path, required=True)
            p.add_argument('--force', action='store_true')
        if action in ('validate', 'preview', 'make'):
            p.add_argument('--layout', type=Path, help='搭配使用的 .leaflayout 文件')
        if action == 'preview':
            p.add_argument('--mode', choices=['markdown', 'todo', 'headings'], default='markdown')
            p.add_argument('--dpi', type=int, choices=[96, 120, 144, 168, 192, 240, 288], default=120)
    args = parser.parse_args()
    if args.action == 'unpack':
        images, doc = read_component(args.source)
        args.output.mkdir()
        for raw, data in images.items():
            group, key, _ = COMPONENTS[doc['name']][raw]
            (args.output / doc[group][key]).write_bytes(data)
        fragment = args.output / 'part.json'
        fragment.write_text(json.dumps(doc, ensure_ascii=False, indent=2), encoding='utf8')
        print(fragment)
        return
    if args.action == 'describe':
        print(dump({'presets': PROPS['base']['enum'], 'components': {
            name: {f'{g}.{k}': spec for g, k, spec in fields.values()}
            for name, fields in COMPONENTS.items()}}).decode())
        return
    if args.action == 'validate' and args.source.suffix.lower() == '.leafpart':
        if args.part or args.layout:
            parser.error('单独校验组件时不接受叠加项')
        _, doc = read_component(args.source)
        print('组件通过 · ' + doc['name'])
        return
    if args.action == 'validate' and args.source.suffix.lower() == '.leaflayout':
        if args.part or args.layout:
            parser.error('单独校验 .leaflayout 时仅需指定版式文件路径')
        doc = layout(args.source)
        print('版式通过 · ' + doc['name'])
        return
    if args.action == 'catalog':
        catalog = {}
        for name in PROPS['base']['enum']:
            style, assets, meta = compile_theme(EXAMPLES / (name + '.json'))
            if assets or meta['name'] != name:
                raise ValueError('内置主题须同名且使用内置图片')
            catalog[name] = style
        result = dump(catalog)
    else:
        origins = {} if args.action == 'inspect' else None
        style, assets, meta = compile_theme(args.source, args.part, origins=origins)
        if args.action == 'inspect':
            print(dump(audit(style, origins)).decode())
            return
        if args.action == 'validate':
            doc = layout(args.layout) if args.layout else None
            print(f"通过 · {meta['name']} · {len(style)} 个字段 · {len(assets)} 张自选图片")
            if doc is not None:
                print('版式通过 · ' + doc['name'])
            return
        if args.action == 'make':
            dest = args.source.with_suffix('.build')
            if dest.exists():
                raise ValueError(f'{dest} 已存在，请更换源文件名或使用 pack 和 preview 分别输出')
            if args.layout and args.layout.suffix.lower() != '.leaflayout':
                raise ValueError('搭配版式应使用 .leaflayout 扩展名')
            form = layout(args.layout) if args.layout else None
            outputs = {mode + '.png': preview(style, assets, mode, 120)
                       for mode in ('markdown', 'todo', 'headings')}
            outputs[args.source.stem + '.leafstyle'] = bundle(style, assets, meta)
            if form is not None:
                outputs['layout.png'] = preview(style, assets, 'markdown', 120, form)
                outputs[args.layout.name] = dump(form)
            dest.mkdir()
            for filename, data in outputs.items():
                (dest / filename).write_bytes(data)
            print(dest)
            return
        result = (bundle(style, assets, meta, getattr(args, 'group', None))
                  if args.action in ('pack', 'component')
                  else preview(style, assets, args.mode, args.dpi, args.layout))
    suffix = {'component': '.leafpart', 'preview': '.png', 'catalog': '.json', 'pack': '.leafstyle'}[args.action]
    if args.output.suffix.lower() != suffix:
        raise ValueError('输出文件应为 ' + suffix)
    with args.output.open('wb' if args.force else 'xb') as f:
        f.write(result)
    print(args.output)


if __name__ == '__main__':
    try:
        main()
    except (ValueError, RuntimeError, zipfile.BadZipFile, OSError, Image.DecompressionBombError, subprocess.SubprocessError) as exc:
        if sys.argv[1:2] == ['inspect']:
            sys.exit(dump({'error': str(exc)}).decode())
        sys.exit(f'错误：{exc}')
