using System;
using System.Collections.Generic;
using System.Linq;
using System.Drawing;
using System.IO;
using System.Text;
using System.Web.Script.Serialization;
using System.Windows.Forms;

using System.Drawing.Drawing2D;

// Static labels use grayscale antialiasing so fractional DPI and offscreen
// drawing don't introduce coloured fringes. Text entry stays fully native.
internal static class DialogText
{
    // Defer complex scripts, non-BMP text and combining marks to the
    // regular text renderer, which provides font fallback and shaping.
    static bool OutlineGlyph(char c)
    {
        return (c >= ' ' && c <= '~') || c == '·' || c == '…' || c == '›' || c == '✓' ||
               (c >= '\u3000' && c <= '\u303f') || (c >= '\u4e00' && c <= '\u9fff') ||
               (c >= '\ue000' && c <= '\uf8ff') || (c >= '\uff01' && c <= '\uff60');
    }
    internal static void Draw(Graphics g,string text,Font font,Rectangle bounds,Color color,TextFormatFlags flags)
    {
        if (string.IsNullOrEmpty(text) || bounds.Width <= 0 || bounds.Height <= 0) return;
        var old = g.TextRenderingHint;
        try
        {
            g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAlias;
            using (var brush = new SolidBrush(color))
            using (var format = StringFormat.GenericTypographic)
            {
                format.FormatFlags &= ~(StringFormatFlags.NoClip | StringFormatFlags.NoFontFallback);
                if ((flags & TextFormatFlags.WordBreak) == 0)
                    format.FormatFlags |= StringFormatFlags.NoWrap;
                if ((flags & TextFormatFlags.EndEllipsis) != 0)
                    format.Trimming = StringTrimming.EllipsisCharacter;
                format.LineAlignment = StringAlignment.Center;
                format.Alignment = (flags & TextFormatFlags.HorizontalCenter) != 0
                    ? StringAlignment.Center : (flags & TextFormatFlags.Right) != 0
                    ? StringAlignment.Far : StringAlignment.Near;
                // Hinting can snap narrow CJK strokes to a one-pixel bitmap.
                // Trace short UI labels as outlines. Keep font fallback for
                // arbitrary user titles, emoji and longer instructions.
                if (text.Length<=32 && (flags & TextFormatFlags.WordBreak)==0 &&
                    text.All(OutlineGlyph) && font.FontFamily.IsStyleAvailable(font.Style))
                {
                    var state=g.Save();
                    try
                    {
                        g.SmoothingMode=SmoothingMode.AntiAlias;
                        g.SetClip(bounds,CombineMode.Intersect);
                        using (var glyphs=new GraphicsPath(FillMode.Winding))
                        {
                            float size = font.Unit==GraphicsUnit.Pixel ? font.Size : font.SizeInPoints*g.DpiY/72f;
                            glyphs.AddString(text,font.FontFamily,(int)font.Style,size,bounds,format);
                            g.FillPath(brush,glyphs);
                            if(!font.Bold)using(var pen=new Pen(Color.FromArgb(38,color),0.42f))
                            {
                                pen.LineJoin=LineJoin.Round;
                                g.DrawPath(pen,glyphs);
                            }
                        }
                        return;
                    }
                    catch (ArgumentException) { /* Non-outline or unavailable font. */ }
                    catch (System.Runtime.InteropServices.ExternalException) { /* GDI+ path unavailable. */ }
                    finally {g.Restore(state);}
                }
                g.DrawString(text,font,brush,bounds,format);
            }
        }
        finally { g.TextRenderingHint = old; }
    }
}

internal sealed class DialogLabel : Label
{
    public DialogLabel(){DoubleBuffered=true;UseMnemonic=false;}
    protected override void OnPaint(PaintEventArgs e)
    {
        var flags=TextFormatFlags.VerticalCenter|TextFormatFlags.EndEllipsis;
        if(TextAlign==ContentAlignment.MiddleRight)flags|=TextFormatFlags.Right;
        if(TextAlign==ContentAlignment.MiddleCenter)flags|=TextFormatFlags.HorizontalCenter;
        if(Height>=Font.Height*2)flags|=TextFormatFlags.WordBreak;
        DialogText.Draw(e.Graphics,Text,Font,ClientRectangle,ForeColor,flags);
    }
}

// Shared by the settings window, the resource picker and the preferences dialog.
// Selection text uses a different tint from a filled primary button in dark mode.
internal sealed class DialogColors
{
    internal static readonly DialogColors Light = new DialogColors(false);
    internal static readonly DialogColors Dark = new DialogColors(true);
    internal static readonly Color Accent = Color.FromArgb(105, 67, 192);
    internal readonly Color Surface, Paper, Ink, Muted, Line, Link, Tint, Preview, Danger;

    private static Color Rgb(int rgb) { return Color.FromArgb(255, Color.FromArgb(rgb)); }
    private DialogColors(bool night)
    {
        Surface = Rgb(night ? 0x1b202d : 0xfefeff);
        Paper = Rgb(night ? 0x232a3a : 0xf4f5fb);
        Ink = Rgb(night ? 0xf1f4fb : 0x1c2030);
        Muted = Rgb(night ? 0xbac3d7 : 0x62697e);
        Line = Rgb(night ? 0x434c62 : 0xdde0ec);
        Link = Rgb(night ? 0xcbbcff : 0x5532bf);
        Tint = Rgb(night ? 0x413968 : 0xe6e2ff);
        Preview = Rgb(night ? 0x272e40 : 0xeff1f9);
        Danger = Rgb(night ? 0xff999e : 0xb72b40);
    }
}

// Keep the native button's hit testing, keyboard, default and dialog behaviour.
internal sealed class DialogButton : Button
{
    internal bool Outline = true;
    internal Color Edge = DialogColors.Light.Line;
    internal Color Highlight = DialogColors.Accent;
    private bool over, pressed;

    internal DialogButton()
    {
        DoubleBuffered = true;
        FlatStyle = FlatStyle.Flat;
        FlatAppearance.BorderSize = 0;
        Cursor = Cursors.Hand;
    }

    protected override void OnMouseEnter(EventArgs e) { base.OnMouseEnter(e); over = true; Invalidate(); }
    protected override void OnMouseLeave(EventArgs e) { base.OnMouseLeave(e); over = false; Invalidate(); }
    protected override void OnMouseDown(MouseEventArgs e) { base.OnMouseDown(e); pressed = e.Button == MouseButtons.Left; Invalidate(); }
    protected override void OnMouseUp(MouseEventArgs e) { pressed = false; base.OnMouseUp(e); Invalidate(); }
    protected override void OnMouseCaptureChanged(EventArgs e) { base.OnMouseCaptureChanged(e); pressed = false; Invalidate(); }

    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.Clear(Parent.BackColor);
        g.SmoothingMode = SmoothingMode.AntiAlias;
        float u = Height / 34f;
        bool focus = Focused && ShowFocusCues;
        using (var shape = Studio.DialogRound(new RectangleF(2, 2, Width-4, Height-4), 7*u))
        using (var fill = new SolidBrush(Enabled ? BackColor : Color.FromArgb(21,Parent.ForeColor)))
        {
            g.FillPath(fill, shape);
            if (Enabled && over)
                using (var wash = new SolidBrush(Color.FromArgb(pressed ? 48 : 20, ForeColor)))
                    g.FillPath(wash, shape);
            if (Enabled && Outline || focus)
                using (var pen = new Pen(focus ? Highlight : Edge, focus ? 2*u : u))
                    g.DrawPath(pen, shape);
            if (focus)
                using (var path = Studio.DialogRound(new RectangleF(5, 5, Width-10, Height-10), 4*u))
                using (var pen = new Pen(ForeColor, u)) g.DrawPath(pen, path);
        }
        var flags = TextFormatFlags.NoPrefix | TextFormatFlags.SingleLine | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis;
        if (TextAlign == ContentAlignment.MiddleCenter) flags |= TextFormatFlags.HorizontalCenter;
        var color = Enabled ? ForeColor : Color.FromArgb(172, Parent.ForeColor);
        DialogText.Draw(g, Text, Font, ClientRectangle, color, flags);
    }
}

internal sealed class SettingToggle : CheckBox
{
    internal bool Sliding;
    internal SettingToggle() { DoubleBuffered = true; Cursor = Cursors.Hand; }
    protected override void OnPaint(PaintEventArgs e)
    {
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        g.Clear(BackColor);
        float u = Height / 28f;
        var accent = DialogColors.Accent;
        if (Sliding)
        {
            float x = Width - 44*u;
            using (var path = Studio.DialogRound(new RectangleF(x, 3*u, 40*u, 22*u), 11*u))
            using (var fill = new SolidBrush(Checked ? accent : DialogColors.Light.Muted))
                g.FillPath(fill, path);
            g.FillEllipse(Brushes.White, x+(Checked ? 20 : 3)*u, 5.5f*u, 17*u, 17*u);
        }
        else
        {
            using (var shape = Studio.DialogRound(new RectangleF(3*u, 5*u, 18*u, 18*u), 4*u))
            using (var edge = new Pen(Checked ? accent : DialogColors.Light.Muted, 1.25f*u))
            {
                if (Checked) using (var fill = new SolidBrush(accent)) g.FillPath(fill, shape);
                g.DrawPath(edge, shape);
            }
            if (Checked)
                using (var pen = new Pen(Color.White, 2*u))
                    g.DrawLines(pen, new[] { new PointF(6*u,14*u), new PointF(10*u,18*u), new PointF(18*u,10*u) });
        }
        var r = Sliding ? new Rectangle(0,0,Width-(int)(48*u),Height) : new Rectangle((int)(26*u),0,Width-(int)(26*u),Height);
        DialogText.Draw(g, Text, Font, r, ForeColor, TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis);
        if (Focused && ShowFocusCues) ControlPaint.DrawFocusRectangle(g, ClientRectangle);
    }
}


// Both dialogs use native non-client dragging and a real, accessible close button.
internal abstract class FramedDialog : Form
{
    private int captionHeight;
    private int originalCaption;
    private Size originalSize;
    private readonly Dictionary<Control,Rectangle> layout = new Dictionary<Control,Rectangle>();
    private readonly Dictionary<Control,Font> fonts = new Dictionary<Control,Font>();
    private bool resizing;
    private float currentRatio = 1;
    protected float BaseUnit;
    protected virtual void OnScaleChanged(float ratio) { }

    protected void TrackLayout(Rectangle area, float unit, Control dynamicContent)
    {
        originalSize = ClientSize;
        originalCaption = captionHeight;
        BaseUnit = unit;
        fonts.Add(this,Font);
        foreach (Control c in Controls)
        {
            layout.Add(c,c.Bounds);
            if (c.Font != Font) fonts.Add(c,c.Font);
            if (c is Panel && c != dynamicContent)
                foreach (Control inner in c.Controls) layout.Add(inner,inner.Bounds);
        }
        MonitorLayout.Center(this,area);
    }

    internal void FitMonitor(Rectangle area,int dpi)
    {
        float ratio = MonitorLayout.Fit(area,dpi,(int)Math.Round(originalSize.Width/BaseUnit),
            (int)Math.Round(originalSize.Height/BaseUnit))/BaseUnit;
        if (Math.Abs(currentRatio-ratio)<.0001f) return;
        SuspendLayout();
        try
        {
            currentRatio = ratio;
            Func<int,int> px = n => (int)Math.Round(n*ratio);
            ClientSize = new Size(px(originalSize.Width),px(originalSize.Height));
            captionHeight = px(originalCaption);
            foreach (var entry in fonts)
                entry.Key.Font = new Font(entry.Value.FontFamily,entry.Value.Size*ratio,entry.Value.Style);
            foreach (var entry in layout)
            {
                var b = entry.Value;
                entry.Key.SetBounds(px(b.X),px(b.Y),px(b.Width),px(b.Height));
            }
            OnScaleChanged(ratio);
        }
        finally { ResumeLayout(true); Invalidate(true); }
    }
    private Color edge, accent;

    protected void InstallCaption(int height, int margin, Color line, Color highlight)
    {
        DoubleBuffered = true;
        edge = line;
        accent = highlight;
        captionHeight = height;
        foreach (Control child in Controls)
        {
            child.Left += margin;
            child.Top += height;
        }
        ClientSize = new Size(ClientSize.Width + 2*margin, ClientSize.Height + height);
        var close = new Studio.FrameButton {
            Danger = true, AccessibleName = "关闭", Anchor = AnchorStyles.Top | AnchorStyles.Right,
            Bounds = new Rectangle(ClientSize.Width - height - margin*2, 2, height, height-4)
        };
        close.Click += (sender, args) => Close();
        Controls.Add(close);
    }

    protected override void OnHandleCreated(EventArgs e)
    {
        base.OnHandleCreated(e);
        Studio.ApplyFrame(Handle, edge);
    }

    protected override void WndProc(ref Message m)
    {
        if (!resizing && Visible && BaseUnit>0 && (m.Msg==0x02E0 || m.Msg==0x0232 || m.Msg==0x007E))
        {
            resizing = true;
            try { if (MonitorLayout.Update(this,ref m,FitMonitor)) return; }
            finally { resizing = false; }
        }
        if (m.Msg == 0x84 && captionHeight > 0)
        {
            long xy = m.LParam.ToInt64();
            var p = PointToClient(new Point((short)xy, (short)(xy>>16)));
            if (p.Y >= 0 && p.Y < captionHeight && p.X >= 0 && p.X < ClientSize.Width - captionHeight*3/2)
            {
                m.Result = (IntPtr)2;
                return;
            }
        }
        base.WndProc(ref m);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        var g = e.Graphics;
        int h = captionHeight;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        using (var pen = new Pen(edge))
        {
            g.DrawRectangle(pen, 0, 0, ClientSize.Width-1, ClientSize.Height-1);
            g.DrawLine(pen, 0, h-1, ClientSize.Width, h-1);
        }
        using (var shape = Studio.DialogRound(new RectangleF(h*.5f,h*.24f,h*.52f,h*.52f),h*.14f))
        using (var fill = new SolidBrush(accent))
        using (var ink = new Pen(Color.White, Math.Max(1,h*.045f)))
        {
            g.FillPath(fill, shape);
            g.DrawLine(ink, h*.61f,h*.43f,h*.91f,h*.43f);
            g.DrawLine(ink, h*.61f,h*.56f,h*.82f,h*.56f);
        }
        using (var title = new Font(Font, FontStyle.Bold))
            DialogText.Draw(g, Text, title, new Rectangle(h*5/4,0,ClientSize.Width-3*h,h), ForeColor,
                TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis);
    }
}

internal sealed class GlobalSettings : FramedDialog
{
    private readonly string path;
    private readonly JavaScriptSerializer json = new JavaScriptSerializer();
    private Dictionary<string, object> values = new Dictionary<string, object>();
    private readonly NumericUpDown width;
    private readonly NumericUpDown height;
    private readonly CheckBox top;
    private readonly CheckBox markdown;
    private readonly CheckBox snap;
    private readonly Label status;

    public GlobalSettings(string dataRoot)
    {
        path = Path.Combine(dataRoot, "preferences.json");
        string loadError = ReadPreferences();

        SuspendLayout();
        AutoScaleMode = AutoScaleMode.None;
        float baseFont = 12.5f / MonitorLayout.SystemScale;
        Font = new Font("Microsoft YaHei UI",baseFont);
        ClientSize = new Size(492, 326);
        StartPosition = FormStartPosition.CenterScreen;
        FormBorderStyle = FormBorderStyle.None;
        MaximizeBox = false;
        MinimizeBox = false;
        Text = "全局设置";
        BackColor = DialogColors.Light.Paper;
        ForeColor = DialogColors.Light.Ink;
        DoubleBuffered = true;

        AddLabel("新建便签", 46, 12, 408, 30, true);
        AddLabel("宽度", 26, 53, 46, 28);
        width = AddSize("宽度（像素）", "width", 80, 53, 220, 1600, 310);
        AddLabel("像素", 179, 53, 50, 28).ForeColor = DialogColors.Light.Muted;
        AddLabel("高度", 252, 53, 46, 28);
        height = AddSize("高度（像素）", "height", 306, 53, 120, 1200, 252);
        AddLabel("像素", 405, 53, 50, 28).ForeColor = DialogColors.Light.Muted;
        top = AddCheck("默认置顶", "top", 26, 93, 184, false);
        markdown = AddCheck("默认开启 Markdown", "markdown", 252, 93, 216, false);
        var hint = AddLabel("在设置中心点「设为新建默认」可更改默认主题。", 26, 128, 440, 26);
        hint.Font = new Font(Font.FontFamily,baseFont*.9f);
        hint.ForeColor = DialogColors.Light.Muted;
        AddLabel("全部便签", 46, 173, 408, 30, true);
        snap = AddCheck("移动时自动吸附到屏幕边缘或相邻便签", "snap", 26, 215, 440, true);
        status = AddLabel(loadError, 18, 272, 232, 48);
        status.BackColor = BackColor;
        status.ForeColor = DialogColors.Light.Danger;
        var cancel = AddButton("取消", 264, Color.White, DialogColors.Light.Ink, DialogColors.Light.Line);
        var save = AddButton("保存", 371, DialogColors.Accent, Color.White, DialogColors.Accent);
        cancel.DialogResult = DialogResult.Cancel;
        save.Click += delegate { Save(); };
        CancelButton = cancel;
        AcceptButton = save;
        ActiveControl = width;
        ResumeLayout(true);
        InstallCaption(35,3,DialogColors.Light.Line,DialogColors.Accent);
        var area = Screen.FromPoint(Cursor.Position).WorkingArea;
        TrackLayout(area,1.25f,null);
        FitMonitor(area,MonitorLayout.Dpi(IntPtr.Zero,area));
        Location = new Point(area.Left+(area.Width-Width)/2,area.Top+(area.Height-Height)/2);
    }

    private string ReadPreferences()
    {
        try
        {
            values = json.Deserialize<Dictionary<string, object>>(File.ReadAllText(path))
                ?? new Dictionary<string, object>();
        }
        catch (FileNotFoundException) { }
        catch (DirectoryNotFoundException) { }
        catch (Exception error)
        {
            if (!(error is IOException || error is UnauthorizedAccessException ||
                  error is ArgumentException || error is InvalidOperationException))
                throw;
            return "无法读取设置，当前显示初始值。";
        }
        return "";
    }

    private Label AddLabel(string text, int x, int y, int w, int h, bool heading = false)
    {
        var label = new DialogLabel
        {
            Text = text,
            Bounds = new Rectangle(x, y, w, h),
            TextAlign = ContentAlignment.MiddleLeft,
            BackColor = heading ? DialogColors.Light.Tint : Color.White,
            Padding = Padding.Empty
        };
        if (heading)
            label.Font = new Font(Font,FontStyle.Bold);
        Controls.Add(label);
        return label;
    }

    private NumericUpDown AddSize(string name, string key, int x, int y, int min, int max, int fallback)
    {
        object stored;
        int value = values.TryGetValue(key, out stored) && stored is int ? (int)stored : fallback;
        var control = new NumericUpDown
        {
            Bounds = new Rectangle(x, y, 91, 30),
            Minimum = min,
            Maximum = max,
            Value = Math.Max(min, Math.Min(max, value)),
            AccessibleName = name
        };
        Controls.Add(control);
        return control;
    }

    private CheckBox AddCheck(string title, string key, int x, int y, int w, bool fallback)
    {
        object stored;
        var control = new SettingToggle
        {
            Sliding = key == "snap",
            BackColor = Color.White,
            Text = title,
            Bounds = new Rectangle(x, y, w, 28),
            Checked = values.TryGetValue(key, out stored) && stored is bool ? (bool)stored : fallback
        };
        Controls.Add(control);
        return control;
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        base.OnPaint(e);
        var g = e.Graphics;
        g.SmoothingMode = SmoothingMode.AntiAlias;
        float u = ClientSize.Width / 498f;
        var body = g.Save();
        g.TranslateTransform(3*u,35*u);
        using (var tint = new SolidBrush(DialogColors.Light.Tint))
        using (var edge = new Pen(DialogColors.Light.Line, u))
        using (var mark = new Pen(DialogColors.Accent, 1.6f*u))
        {
            foreach (int y in new[] { 11, 172 })
            {
                float end = (y == 11 ? 161 : 258)*u;
                using (var shape = Studio.DialogRound(new RectangleF(14*u, y*u, 464*u, end-y*u), 9*u))
                {
                    g.FillPath(tint, shape);
                    var state = g.Save();
                    g.SetClip(shape);
                    g.FillRectangle(Brushes.White, 14*u, (y+32)*u, 464*u, end-(y+32)*u);
                    g.Restore(state);
                    g.DrawPath(edge, shape);
                }
                float cy = (y + 16)*u;
                if (y == 11)
                {
                    g.DrawRectangle(mark, 28*u, cy-7*u, 13*u, 14*u);
                    g.DrawLine(mark, 31*u, cy, 38*u, cy);
                    g.DrawLine(mark, 34.5f*u, cy-3.5f*u, 34.5f*u, cy+3.5f*u);
                }
                else
                {
                    g.DrawPolygon(mark, new[] { new PointF(26*u,cy-3*u), new PointF(34*u,cy-7*u),
                        new PointF(42*u,cy-3*u), new PointF(34*u,cy+u) });
                    g.DrawLines(mark, new[] { new PointF(26*u,cy+u), new PointF(34*u,cy+5*u), new PointF(42*u,cy+u) });
                }
            }
        }
        g.Restore(body);
    }

    private Button AddButton(string title, int x, Color background, Color foreground, Color border)
    {
        var button = new DialogButton
        {
            Text = title,
            Bounds = new Rectangle(x, 272, 99, 41),
            FlatStyle = FlatStyle.Flat,
            BackColor = background,
            ForeColor = foreground
        };
        button.Edge = border;
        Controls.Add(button);
        return button;
    }

    private void Save()
    {
        values["width"] = (int)width.Value;
        values["height"] = (int)height.Value;
        values["top"] = top.Checked;
        values["snap"] = snap.Checked;
        values["markdown"] = markdown.Checked;
        try
        {
            Directory.CreateDirectory(Path.GetDirectoryName(path));
            AtomicFile.Save(path,Encoding.UTF8.GetBytes(json.Serialize(values)),true);
            DialogResult = DialogResult.OK;
            Close();
        }
        catch (Exception error)
        {
            if (!(error is IOException || error is UnauthorizedAccessException))
                throw;
            status.Text = "无法保存设置，请检查后重试。";
            status.AccessibleDescription = error.Message;
        }
    }

}

internal static class AtomicFile
{
    internal static void Save(string path,byte[] bytes,bool replace)
    {
        string temporary = path + "." + Guid.NewGuid().ToString("N") + ".tmp";
        bool owned=false;
        try
        {
            using (var file = new FileStream(temporary,FileMode.CreateNew,FileAccess.Write,FileShare.None))
            {
                owned=true;
                file.Write(bytes,0,bytes.Length);
                file.Flush(true);
            }
            if (replace && File.Exists(path)) File.Replace(temporary,path,null);
            else File.Move(temporary,path);
            owned=false;
        }
        finally
        {
            if(owned) File.Delete(temporary);
        }
    }
}
