using System;
using System.IO;
using System.IO.Compression;
using System.Linq;
using System.Drawing;
using System.Drawing.Imaging;
using System.Drawing.Drawing2D;
using System.Collections.Generic;
using System.Windows.Forms;
using System.Web.Script.Serialization;
using System.Runtime.InteropServices;
using System.IO.MemoryMappedFiles;
using System.Diagnostics;
using System.Text;
using Map=System.Collections.Generic.Dictionary<string,object>;

// Legacy WinForms uses system-DPI point fonts. Recalculate from logical
// geometry, never from the previous monitor's already-rounded dimensions.
internal static class MonitorLayout {
 [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr context);
 [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr window);
 [DllImport("user32.dll")] static extern IntPtr MonitorFromPoint(Point point,uint flags);
 [DllImport("shcore.dll")] static extern int GetDpiForMonitor(IntPtr monitor,int kind,out uint x,out uint y);
 public static bool Enable(){
 try{return SetProcessDpiAwarenessContext(new IntPtr(-4));}
 catch(EntryPointNotFoundException){return false;}
 }
 public static float SystemScale {
 get{using(var g=Graphics.FromHwnd(IntPtr.Zero))return g.DpiX/96f;}
 }
 public static int Dpi(IntPtr window,Rectangle area){
 try{
 if(window!=IntPtr.Zero){
 uint dpi=GetDpiForWindow(window);
 if(dpi!=0)return (int)dpi;
 }
 uint x,y;
 if(GetDpiForMonitor(MonitorFromPoint(new Point(area.Left,area.Top),2),0,out x,out y)==0)return (int)x;
 }catch(EntryPointNotFoundException){}catch(DllNotFoundException){}
 return (int)Math.Round(SystemScale*96);
 }
 public static float Fit(Rectangle work,int dpi,int width,int height){
 return Math.Max(.5f,Math.Min(dpi/96f,Math.Min((work.Width-24)/(float)width,(work.Height-24)/(float)height)));
 }
 public static void Center(Form f,Rectangle area){
 // Automated captures set a manual, off-screen location before this call.
 if(f.StartPosition!=FormStartPosition.CenterScreen)return;
 f.StartPosition=FormStartPosition.Manual;
 f.Location=new Point(area.Left+(area.Width-f.Width)/2,area.Top+(area.Height-f.Height)/2);
 }
 public static bool Update(Form f,ref Message message,Action<Rectangle,int> apply){
 bool change=message.Msg==0x02E0;
 if(!change&&message.Msg!=0x0232&&message.Msg!=0x007E)return false;
 if(f.WindowState==FormWindowState.Minimized||f.IsDisposed)return false;
 Rectangle bounds=f.Bounds;
 if(change&&message.LParam!=IntPtr.Zero){
 var r=message.LParam;
 bounds=Rectangle.FromLTRB(Marshal.ReadInt32(r),Marshal.ReadInt32(r,4),Marshal.ReadInt32(r,8),Marshal.ReadInt32(r,12));
 }
 var area=Screen.FromRectangle(bounds).WorkingArea;
 apply(area,change?(int)(message.WParam.ToInt64()&65535):Dpi(f.Handle,area));
 int x=Math.Max(area.Left,Math.Min(bounds.Left,area.Right-f.Width));
 int y=Math.Max(area.Top,Math.Min(bounds.Top,area.Bottom-f.Height));
 f.Location=new Point(x,y);
 return change;
 }
}

class Studio:Form {
 [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr h,int msg,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
 [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr hwnd,int attribute,ref int value,int size);
 const int HeaderHeight=44;
 string noteTitle;
 [StructLayout(LayoutKind.Sequential)] struct Margins {public int Left,Right,Top,Bottom;}
 [DllImport("dwmapi.dll")] static extern int DwmExtendFrameIntoClientArea(IntPtr hwnd,ref Margins margins);
 protected override CreateParams CreateParams{
 get{
 var cp=base.CreateParams;
 cp.Style|=0x80000|0x20000; // WS_SYSMENU and WS_MINIMIZEBOX, without a native caption.
 return cp;
 }}
 void ThemeFrame(){
 if(!IsHandleCreated)return;
 ApplyFrame(Handle,Edge);
 Invalidate();
 }
 internal static void ApplyFrame(IntPtr window,Color edge){
 int corners=2,border=ColorTranslator.ToWin32(edge);
 DwmSetWindowAttribute(window,33,ref corners,sizeof(int));
 DwmSetWindowAttribute(window,34,ref border,sizeof(int));
 var margins=new Margins{Bottom=1};
 DwmExtendFrameIntoClientArea(window,ref margins);
 }
 bool refitting;
 void FitMonitor(Rectangle work,int dpi){
 float next=MonitorLayout.Fit(work,dpi,1024,666+HeaderHeight);
 if(Math.Abs(next-scale)<.0001f)return;
 int previousMode=mode.SelectedIndex;
 int offset=(int)Math.Round(-fields.AutoScrollPosition.Y*next/scale);
 int previousZoom=requestedZoom;
 SuspendLayout();
 try{
 busy=true;timer.Stop();
 var previous=picture.Image;
 while(Controls.Count>0)Controls[0].Dispose();
 if(previous!=null)previous.Dispose();
 nav.Clear();
 scale=next;fontScale=next/MonitorLayout.SystemScale;
 Font=new Font("Microsoft YaHei UI",10*fontScale);
 ClientSize=new Size(D(1024),D(666)+D(HeaderHeight));
 Build();
 source.Items.Clear();source.Items.AddRange(labels.ToArray());source.SelectedIndex=index;
 mode.SelectedIndex=previousMode;
 Rebuild();fields.AutoScrollPosition=new Point(0,offset);
 requestedZoom=previousZoom;RefreshNote();ThemeFrame();
 }finally{busy=false;ResumeLayout(true);}
 }
 protected override void WndProc(ref Message m){
 if(!refitting&&picture!=null&&Visible&&(m.Msg==0x02E0||m.Msg==0x0232||m.Msg==0x007E)){
 refitting=true;
 try{if(MonitorLayout.Update(this,ref m,FitMonitor))return;}finally{refitting=false;}
 }
 if(m.Msg==0x84){ // WM_NCHITTEST: Windows handles caption dragging and the system menu.
 long xy=m.LParam.ToInt64();
 Point p=PointToClient(new Point((short)xy,(short)(xy>>16)));
 if(p.Y>=0&&p.Y<D(HeaderHeight)&&p.X>=0&&p.X<D(892)){
 m.Result=(IntPtr)2;return;
 }}
 base.WndProc(ref m);
 }
 protected override void OnPaint(PaintEventArgs e){
 base.OnPaint(e);
 var g=e.Graphics;
 g.SmoothingMode=SmoothingMode.AntiAlias;
 int h=D(HeaderHeight);
 using(var pen=new Pen(Edge))g.DrawLine(pen,0,h-1,Width,h-1);
 using(var shape=Round(new RectangleF(D(17),D(11),D(22),D(22)),D(6)))
 using(var fill=new SolidBrush(Accent))
 using(var pen=new Pen(Color.White,Math.Max(1,scale*1.5f))){
 g.FillPath(fill,shape);
 g.DrawLine(pen,D(22),D(19),D(34),D(19));
 g.DrawLine(pen,D(22),D(24),D(30),D(24));
 }
 var flags=TextFormatFlags.VerticalCenter|TextFormatFlags.NoPrefix|TextFormatFlags.SingleLine|TextFormatFlags.EndEllipsis|TextFormatFlags.NoPadding;
 using(var brand=new Font(Font.FontFamily,11*fontScale,FontStyle.Bold))
 DialogText.Draw(g,"轻笺设置",brand,new Rectangle(D(49),0,D(150),h),TextInk,flags);
 using(var line=new Pen(Edge))g.DrawLine(line,D(176),D(13),D(176),D(31));
 DialogText.Draw(g,"当前便签  ·  "+noteTitle,Font,new Rectangle(D(204),0,D(668),h),Muted,flags);
 }
 internal sealed class FrameButton:Button{
 public bool Danger;bool Over;
 public FrameButton(){DoubleBuffered=true;FlatStyle=FlatStyle.Flat;FlatAppearance.BorderSize=0;TabStop=false;}
 protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);Over=true;Invalidate();}
 protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);Over=false;Invalidate();}
 protected override void OnPaint(PaintEventArgs e){
 var g=e.Graphics;
 g.Clear(BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
 if(Over)using(var path=Round(new RectangleF(0,0,Width-1,Height-1),Height/5f))
 using(var fill=new SolidBrush(Danger?Hex(0xc63549):Soft))g.FillPath(fill,path);
 float x=Width/2f,y=Height/2f,d=Height*.17f;
 using(var pen=new Pen(Danger&&Over?Color.White:ForeColor,Math.Max(1,Height/22f))){
 if(Danger){g.DrawLine(pen,x-d,y-d,x+d,y+d);g.DrawLine(pen,x+d,y-d,x-d,y+d);}
 else g.DrawLine(pen,x-d,y,x+d,y);
 }
 }}
 void FrameControls(){
 skin=(Tile)B(this,"",892,6,34,32,ChangeLook);
 ((Tile)skin).Icon=night?"\uE706":"\uE708";skin.BackColor=Surface;
 skin.AccessibleName=night?"浅色外观":"深色外观";tip.SetToolTip(skin,skin.AccessibleName);
 var min=Place(this,new FrameButton{AccessibleName="最小化"},936,6,36,32);
 var close=Place(this,new FrameButton{Danger=true,AccessibleName="关闭"},978,6,36,32);
 min.Click+=(a,b)=>WindowState=FormWindowState.Minimized;
 close.Click+=(a,b)=>Close();
 tip.SetToolTip(min,"最小化");tip.SetToolTip(close,"关闭");
 }
 readonly JavaScriptSerializer json=new JavaScriptSerializer();
 readonly int pid=Process.GetCurrentProcess().Id;
 readonly string root=Path.Combine(DataRoot(),"Themes");
 readonly IntPtr note;
 MemoryMappedFile sharedSection;MemoryMappedViewAccessor view;
 Map current,original,defaults;
 const int Auto=0x1000000;

 static Color Hex(int x){return Color.FromArgb(x>>16&255,x>>8&255,x&255);}
 static Color TextInk,Muted,Mint,Soft,Paper,Surface,Edge,Accent,Hover,Danger,PreviewTone;
 static Color Blend(Color a,Color b,int t){
 return Color.FromArgb((a.R*(255-t)+b.R*t)/255,(a.G*(255-t)+b.G*t)/255,(a.B*(255-t)+b.B*t)/255);
 }
 class ListRenderer:ToolStripRenderer{
 protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e){e.Graphics.Clear(Surface);}
 protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e){
 using(var pen=new Pen(Edge))e.Graphics.DrawRectangle(pen,0,0,e.ToolStrip.Width-1,e.ToolStrip.Height-1);}
 protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e){
 var item=e.Item as ToolStripMenuItem;
 if(item==null||(!item.Selected&&!item.Checked))return;
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;
 float u=item.Height/32f;
 using(var path=Round(new RectangleF(4*u,u,item.Width-8*u,item.Height-2*u),7*u))
 using(var brush=new SolidBrush(item.Selected?Soft:Hover))g.FillPath(brush,path);
 }
 protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e){
 var item=e.Item as ToolStripMenuItem;
 e.TextColor=!e.Item.Enabled?Muted:e.Item.Selected||item!=null&&item.Checked?Mint:TextInk;
 base.OnRenderItemText(e);
 }
 protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e){
 using(var f=new Font("Segoe MDL2 Assets",e.Item.Font.Size))
 DialogText.Draw(e.Graphics,"\uE73E",f,new Rectangle(e.ImageRectangle.X+3,e.ImageRectangle.Y,e.ImageRectangle.Width,e.ImageRectangle.Height),Mint,TextFormatFlags.NoPadding|TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
 }
 }
 static ContextMenuStrip Choices(Control owner,bool checks){
 int margin=Math.Max(3,owner.Font.Height/4);
 return new ContextMenuStrip{Renderer=new ListRenderer(),ShowImageMargin=false,ShowCheckMargin=checks,
 BackColor=Surface,ForeColor=TextInk,Font=owner.Font,Padding=new Padding(1,margin,1,margin)};
 }
 bool night;
 Button undo,redo,reset,apply,zoomText,skin;
 Label changeCount;
 Panel rail,stage;
 int level=1,section,hit,zoom=100,requestedZoom=100,backdrop;
 string palette="",snapshot;
 readonly Stack<string> past=new Stack<string>(),future=new Stack<string>();
 readonly List<KeyValuePair<int,Rectangle>> zones=new List<KeyValuePair<int,Rectangle>>();
 readonly ToolTip tip=new ToolTip();
 static GraphicsPath Round(RectangleF r,float radius){
 var path=new GraphicsPath();float d=radius*2;
 path.AddArc(r.Left,r.Top,d,d,180,90);path.AddArc(r.Right-d,r.Top,d,d,270,90);
 path.AddArc(r.Right-d,r.Bottom-d,d,d,0,90);path.AddArc(r.Left,r.Bottom-d,d,d,90,90);path.CloseFigure();return path;
 }
 class Tile:Button{
 public string Icon="",Detail=""; public int Swatch=-1;public bool Selected,Outline,Dot,Sample;
 bool over;
 public Tile(){DoubleBuffered=true;FlatStyle=FlatStyle.Flat;FlatAppearance.BorderSize=0;UseVisualStyleBackColor=false;}
 protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);over=true;Invalidate();}
 protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);over=false;Invalidate();}
 protected override void OnPaint(PaintEventArgs e){
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;float u=Font.SizeInPoints/10f*g.DpiX/96f;
 g.Clear(Parent.BackColor);var r=new RectangleF(1,1,Width-2,Height-2);
 Color fg=Enabled?ForeColor:Muted;
 if(Sample){
 using(var shape=Round(r,9*u))
 using(var fill=new SolidBrush(BackColor))
 using(var border=new Pen(Selected||Focused&&ShowFocusCues?Mint:over?Muted:Edge,Selected?2*u:u)){
 g.FillPath(fill,shape);g.DrawPath(border,shape);}
 // Miniature title and text lines use the actual theme colours.
 using(var a=new SolidBrush(Hex(Swatch)))
 using(var ink=new SolidBrush(Color.FromArgb(188,fg))){
 g.FillEllipse(a,12*u,14*u,6*u,6*u);
 g.FillRectangle(ink,21*u,16*u,14*u,2*u);
 g.FillRectangle(ink,12*u,25*u,23*u,2*u);
 g.FillRectangle(ink,12*u,31*u,16*u,2*u);}
 int start=(int)(43*u),width=Width-start-(int)((Selected?25:6)*u);
 var format=TextFormatFlags.NoPrefix|TextFormatFlags.EndEllipsis|TextFormatFlags.VerticalCenter|TextFormatFlags.SingleLine|TextFormatFlags.NoPadding;
 if(Detail.Length>0){
 int middle=Height/2;
 DialogText.Draw(g,Text,Font,new Rectangle(start,(int)(3*u),width,middle),fg,format);
 using(var sub=new Font(Font.FontFamily,Font.Size*.86f))
 DialogText.Draw(g,Detail,sub,new Rectangle(start,middle,width,middle-(int)(3*u)),Blend(BackColor,fg,199),format);
 }else DialogText.Draw(g,Text,Font,new Rectangle(start,0,width,Height),fg,format);
 if(Selected)using(var check=new Font("Segoe MDL2 Assets",Font.Size))
 DialogText.Draw(g,"\uE73E",check,new Rectangle(Width-(int)(26*u),0,(int)(24*u),Height),fg,TextFormatFlags.NoPadding|TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
 return;
 }
 bool focus=Focused&&ShowFocusCues;
 if(Dot&&Text==""&&Swatch>=0){
 float inset=Math.Max(2,2*u);
 var box=new RectangleF(inset,inset,Width-2*inset,Height-2*inset);
 using(var shape=Round(box,8*u))
 using(var fill=new SolidBrush(Hex(Swatch)))
 using(var edge=new Pen(Selected||focus?Mint:over?Blend(Edge,Mint,180):Blend(Hex(Swatch),Hex(0x38333f),32),Selected||focus?1.9f*u:u)){
 g.FillPath(fill,shape);g.DrawPath(edge,shape);
 }
 if(Selected){
 var ink=((Swatch>>16)*299+((Swatch>>8)&255)*587+(Swatch&255)*114)>148000?Hex(0x502aab):Color.White;
 using(var pen=new Pen(ink,2.4f*u)){
 pen.StartCap=pen.EndCap=LineCap.Round;pen.LineJoin=LineJoin.Round;
 g.DrawLines(pen,new[]{new PointF(Width/2-6*u,Height/2),new PointF(Width/2-2*u,Height/2+4*u),new PointF(Width/2+6*u,Height/2-4*u)});
 }}
 return;
 }
 Color fillColor=BackColor;
 if(Enabled&&over&&Swatch<0)fillColor=BackColor==Accent?Blend(Accent,Color.Black,30):BackColor==Soft?Blend(Soft,Mint,22):Hover;
 using(var path=Round(r,8*u))using(var brush=new SolidBrush(fillColor)){
 g.FillPath(brush,path);
 if(Outline||focus)using(var pen=new Pen(focus?Mint:Selected?Blend(Edge,Mint,152):over?Blend(Edge,Mint,125):Edge,focus?1.6f*u:u))g.DrawPath(pen,path);}
 if(Selected&&Icon!=""&&BackColor!=Accent&&BackColor!=Soft){
 using(var mark=Round(new RectangleF(4*u,Height/2f-8*u,3*u,16*u),1.5f*u))
 using(var accent=new SolidBrush(Mint))g.FillPath(accent,mark);
 }
 int x=0;var rect=ClientRectangle;
 if(Icon!=""){
 int w=(int)(39*u);using(var font=new Font("Segoe MDL2 Assets",Font.Size+1))
 DialogText.Draw(g,Icon,font,new Rectangle(1,0,Text==""?Width:w,Height),fg,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter|TextFormatFlags.NoPadding);
 x=w;}
 if(Swatch>=0){
 int d=(int)((Dot?23:15)*u);
 int l=Dot?(Width-d)/2:(int)(10*u),t=Dot?(int)(7*u):(Height-d)/2;
 using(var path=Round(new RectangleF(l,t,d,d),u*(Dot?6:4)))
 using(var brush=new SolidBrush(Hex(Swatch)))
 using(var pen=new Pen(Blend(Hex(Swatch),TextInk,56),Math.Max(1,u))){
 g.FillPath(brush,path);g.DrawPath(pen,path);
 }
 if(Selected||over)using(var frame=Round(new RectangleF(l-2*u,t-2*u,d+4*u,d+4*u),u*(Dot?8:6)))
 using(var pen=new Pen(Selected?Mint:Blend(Edge,Mint,124),Selected?2*u:u))g.DrawPath(pen,frame);
 if(Selected)DialogText.Draw(g,"✓",Font,new Rectangle(l,t,d,d),((Swatch>>16)*299+((Swatch>>8)&255)*587+(Swatch&255)*114)>148000?Color.Black:Color.White,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
 if(Dot)rect=new Rectangle(0,t+d+2,Width,Height-t-d-2);else x=l+d+(int)(6*u);
 }
 if(this is SelectButton){x=(int)(9*u);rect.Width-=Height;}rect.X+=x;rect.Width-=x;
 var flags=TextFormatFlags.EndEllipsis|TextFormatFlags.VerticalCenter|TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix;
 if(TextAlign==ContentAlignment.MiddleCenter&&Icon=="")flags|=TextFormatFlags.HorizontalCenter;
 DialogText.Draw(g,Text,Font,rect,fg,flags);
 }
 }
 class Switch:CheckBox{
 bool over;
 public Switch(){DoubleBuffered=true;AutoSize=false;Cursor=Cursors.Hand;}
 protected override void OnMouseEnter(EventArgs e){base.OnMouseEnter(e);over=true;Invalidate();}
 protected override void OnMouseLeave(EventArgs e){base.OnMouseLeave(e);over=false;Invalidate();}
 protected override void OnPaint(PaintEventArgs e){
 var g=e.Graphics;g.Clear(Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
 float u=Height/30f;
 Color track=Checked?Accent:Blend(Surface,TextInk,115);
 if(!Enabled)track=Edge;
 else if(over)track=Blend(track,TextInk,36);
 using(var path=Round(new RectangleF(3*u,4*u,40*u,22*u),11*u))
 using(var fill=new SolidBrush(track))g.FillPath(fill,path);
 g.FillEllipse(Brushes.White,(Checked?23:6)*u,7*u,16*u,16*u);
 if(Focused&&ShowFocusCues)using(var focus=new Pen(Mint,u))
 using(var border=Round(new RectangleF(u,2*u,44*u,26*u),13*u))g.DrawPath(focus,border);
 }
 }
 class PreviewSurface:Panel{
 public Image Image;
 public PreviewSurface(){DoubleBuffered=true;BackColor=Color.Transparent;Cursor=Cursors.Hand;}
 protected override void OnPaint(PaintEventArgs e){
 if(Image!=null){
 if(Image.Size==ClientSize)e.Graphics.DrawImageUnscaled(Image,0,0);
 else{
 var state=e.Graphics.Save();
 e.Graphics.InterpolationMode=InterpolationMode.HighQualityBicubic;
 e.Graphics.PixelOffsetMode=PixelOffsetMode.Half;
 e.Graphics.DrawImage(Image,ClientRectangle);
 e.Graphics.Restore(state);
 }}
 base.OnPaint(e);
 }
 }
 class Sheet:Panel{public Sheet(){DoubleBuffered=true;}}
 void Colors(){
 var palette=night?DialogColors.Dark:DialogColors.Light;
 Surface=palette.Surface;Paper=palette.Paper;TextInk=palette.Ink;Muted=palette.Muted;Edge=palette.Line;
 Mint=palette.Link;Soft=palette.Tint;Accent=DialogColors.Accent;PreviewTone=palette.Preview;
 Hover=Blend(Surface,Mint,night?25:16);Danger=palette.Danger;
 }
 void History(){
 if(busy)return;
 string next=json.Serialize(current);
 if(next==snapshot)return;
 past.Push(snapshot);snapshot=next;future.Clear();Counts();
 }
 void Counts(){
 int count=0;
 foreach(var k in current.Keys){
 if(current[k] is System.Collections.IList){
 var list=(System.Collections.IList)current[k];var src=(System.Collections.IList)original[k];
 for(int i=0;i<list.Count;i++)if(!Equals(list[i],src[i]))count++;
 }else if(!Equals(current[k],original[k]))count++;
 }
 stale=count>0;changeCount.Text=stale?count+" 项更改待应用":"";
 undo.Enabled=past.Count>0;redo.Enabled=future.Count>0;
 }
 void Travel(bool forward){
 var from=forward?future:past;var to=forward?past:future;
 if(from.Count==0)return;
 to.Push(snapshot);snapshot=from.Pop();current=json.Deserialize<Map>(snapshot);
 Counts();Redraw();RefreshNote();
 }
 protected override bool ProcessCmdKey(ref Message msg,Keys key){
 if(key==System.Windows.Forms.Keys.Escape){if(ActiveControl is ComboBox&&((ComboBox)ActiveControl).DroppedDown){((ComboBox)ActiveControl).DroppedDown=false;return true;}if(palette!=""){palette="";Redraw();}else Close();return true;}
 if(key==(System.Windows.Forms.Keys.Control|System.Windows.Forms.Keys.Z)){Travel(false);return true;}
 if(key==(System.Windows.Forms.Keys.Control|System.Windows.Forms.Keys.Y)){Travel(true);return true;}
 return base.ProcessCmdKey(ref msg,key);
 }
 void Redraw(){int off=-fields.AutoScrollPosition.Y;Rebuild();fields.AutoScrollPosition=new Point(0,off);}
 void ReadZones(int at){
 zones.Clear();int n=view.ReadInt32(at);
 for(int i=0;i<n&&i<512;i++){at+=4;int key=view.ReadInt32(at);
 var box=new Rectangle(view.ReadInt32(at+4),view.ReadInt32(at+8),view.ReadInt32(at+12),view.ReadInt32(at+16));
 zones.Add(new KeyValuePair<int,Rectangle>(key,box));at+=16;}
 picture.Invalidate();
 }
 Rectangle ScaleBox(Rectangle r){
 double sx=(double)picture.Width/picture.Image.Width,sy=(double)picture.Height/picture.Image.Height;
 return Rectangle.FromLTRB((int)Math.Floor(r.Left*sx),(int)Math.Floor(r.Top*sy),(int)Math.Ceiling(r.Right*sx),(int)Math.Ceiling(r.Bottom*sy));
 }
 void Pick(object sender,MouseEventArgs e){
 if(suppressPick){suppressPick=false;return;}
 if(picture.Image==null)return;
 for(int i=zones.Count-1;i>=0;i--){
 var zone=zones[i];if(!ScaleBox(zone.Value).Contains(e.Location))continue;
 int key=zone.Key;
 if(key>=11&&key<=16)level=key-11;
 int dest=key==10?9:key>=20?5:key>=11?4:key;
 int which=key==23?3:key==24?2:key>=20?1:0;
 Navigate(dest,which,true);hit=key;picture.Invalidate();return;
 }}
 void Outline(object obj,PaintEventArgs e){
 if(hit==0||picture.Image==null)return;
 var box=zones.FirstOrDefault(z=>z.Key==hit);
 if(box.Key==0)return;
 var r=ScaleBox(box.Value);r.Inflate(D(2),0);r.Intersect(new Rectangle(1,1,picture.Width-3,picture.Height-3));
 if(r.Width<D(5)||r.Height<D(6))return;
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;
 using(var pen=new Pen(Light(I("bg"))<0.3?Hex(0xd6bcff):Hex(0x674ac4),Math.Max(1,scale)){DashStyle=DashStyle.Dash})
 using(var p=Round(r,D(3)))g.DrawPath(pen,p);
 if(hit>=11&&hit<=16&&r.Right+D(42)<picture.Width){
 var label=new Rectangle(r.Right+D(6),r.Top+Math.Max(0,(r.Height-D(19))/2),D(30),D(19));
 using(var b=new SolidBrush(Soft))using(var path=Round(label,D(5)))g.FillPath(b,path);
 DialogText.Draw(g,"H"+(hit-10),Font,label,Mint,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter);
 }}
 void SetZoom(int value){
 requestedZoom=value;
 var src=picture.Image;
 int sw=src==null?D(326):src.Width,sh=src==null?D(338):src.Height;
 double limit=Math.Min((stage.Width-D(16))/(double)sw,(stage.Height-D(16))/(double)sh);
 int maxZoom=Math.Max(1,Math.Min(115,(int)Math.Floor(100*limit)));
 zoom=Math.Min(maxZoom,Math.Max(Math.Min(60,maxZoom/2+10),value));
 double fit=zoom/100.0;
 int w=Math.Max(1,(int)Math.Round(sw*fit)),h=Math.Max(1,(int)Math.Round(sh*fit));
 zoomText.Text=zoom+"%";
 picture.SetBounds((stage.Width-w)/2,(stage.Height-h)/2,w,h);stage.Invalidate();
 }
 void DrawStage(object o,PaintEventArgs e){
 var g=e.Graphics;g.Clear(PreviewTone);
 if(backdrop!=0){
 g.SmoothingMode=SmoothingMode.AntiAlias;
 using(var shape=Round(new RectangleF(1,1,stage.Width-2,stage.Height-2),D(8)))
 using(var fill=new SolidBrush(Hex(backdrop==1?0x32394b:0xfbf9f2)))g.FillPath(fill,shape);
 }
 // The Rust preview already contains the per-note shadow and alpha.
 }

 void Section(int n,string name){
 var button=(Tile)B(fields,name,0,cursorY,350,36,()=>{
 palette="";section=section==n?-1:n;page=section<=0?4:5;
 hit=section==0?11+level:section==1?20:section==2?24:section==3?23:0;
 Rebuild();mode.SelectedIndex=section==0&&level!=1&&level!=2?3:1;RefreshNote();
 });
 button.Icon=section==n?"\uE70D":"\uE76C";button.TextAlign=ContentAlignment.MiddleLeft;button.BackColor=Surface;
 button.Font=new Font(Font.FontFamily,10.5f*fontScale,FontStyle.Bold);
 cursorY+=40;
 }
 void Markdown(){
 Section(0,"标题层级");
 if(section==0){
 for(int i=0;i<6;i++){
 int n=i;var b=(Tile)B(fields,"H"+(i+1),i*59,cursorY,54,30,()=>{
 level=n;palette="";hit=11+n;Rebuild();
 if(!zones.Any(z=>z.Key==hit))mode.SelectedIndex=3;RefreshNote();
 });
 b.BackColor=i==level?Soft:Paper;b.ForeColor=i==level?Mint:TextInk;
 }
 cursorY+=42;string k=":"+level;
 Combo(fields,128,Row("字重","heading_bold"+k),195,new[]{"常规","粗体"},(bool)Get("heading_bold"+k)?1:0,i=>Put("heading_bold"+k,i==1));
 int y=Row("字号","heading_size"+k);string key="heading_size"+k;
 int size=I(key);int effective=size==0?I("size")+new[]{5,3,1,0,0,0}[level]:size;
 B(fields,"−",128,y,32,30,()=>{Put(key,Math.Max(8,effective-1));Redraw();});
 var sizeButton=B(fields,effective+" px"+(size==0?" · 自动":""),163,y,125,30,()=>{Put(key,0);Redraw();});
 tip.SetToolTip(sizeButton,"点击恢复自动字号");
 B(fields,"＋",291,y,32,30,()=>{Put(key,Math.Min(48,effective+1));Redraw();});
 Colour("heading_color"+k,"颜色");
 }
 Section(1,"行内样式");
 if(section==1){Colour("strong","粗体颜色");Colour("em","斜体颜色");Colour("highlight","高亮底色",false);}
 Section(2,"引用");
 if(section==2){Colour("quote","引用文字");Colour("quote_line","引用竖线");Colour("quote_bg","引用底色");}
 Section(3,"代码");
 if(section==3){Family("code_face","代码字体");Colour("code","文字颜色");Colour("code_bg","代码底色");Number("code_radius","圆角",0,14);}
 }
 int Value(Map a,string key){
 var k=key.Split(':');object v=a[k[0]];if(k.Length>1)v=((System.Collections.IList)v)[int.Parse(k[1])];return Convert.ToInt32(v);
 }
 int Actual(Map a,string key){
 int c=Value(a,key);if(c!=Auto)return c;

 if(key=="bar_bg"||key=="quote_bg"||key=="code_bg")return (int)a["bg"];
 if(key=="check_color"||key=="progress_color"||key=="accent")return (int)a["accent"]==Auto?0xe29b20:(int)a["accent"];
 return (int)a["ink"];
 }
 void Colour(string key,string label,bool inherit=true){
 int y=Row(label,key);int val=I(key);
 var b=(Tile)B(fields,val==Auto?"继承":"#"+val.ToString("X6"),106,y,126,30,()=>{
 using(var cd=new ColorDialog{FullOpen=true,Color=Hex(Actual(current,key))})if(cd.ShowDialog(this)==DialogResult.OK){Put(key,cd.Color.ToArgb()&0xffffff);Redraw();}});
 b.Swatch=Actual(current,key);b.Outline=true;b.BackColor=Surface;b.AccessibleName=label+" "+b.Text;
 b.MouseUp+=(o,e)=>{if(e.Button==MouseButtons.Right)EditHex(key);};
 b.KeyDown+=(o,e)=>{if(e.KeyCode==System.Windows.Forms.Keys.F2){e.Handled=true;EditHex(key);}};
 tip.SetToolTip(b,"点击选色，右键或 F2 输入 HEX");
 var show=B(fields,palette==key?"收起":"借用颜色",238,y,88,30,()=>{
 palette=palette==key?"":key;Redraw();
 if(palette!=""&&fields.Controls["samples"]!=null)fields.ScrollControlIntoView(fields.Controls["samples"]);
 });
 show.BackColor=Soft;show.ForeColor=Mint;
 if(palette!=key)return;
 var card=Place(fields,new Sheet{BackColor=Soft,Name="samples"},0,cursorY,337,134);
 L(card,"仅更改 "+(key.StartsWith("heading")?"H"+(level+1)+" ":"")+label,10,3,198,26,9,true).ForeColor=Mint;
 var more=B(card,"更多主题 ▾",232,3,97,25,()=>{
 var menu=Choices(this,false);for(int i=0;i<themes.Count;i++){int j=i;menu.Items.Add(labels[i],null,(o,e)=>{Put(key,Actual(themes[j],key));Redraw();});}
 menu.Closed+=(o,e)=>menu.Dispose();menu.Show(Cursor.Position);
 });more.BackColor=Soft;
 var ids=new[]{7,4,1,2};var names=new[]{"鸢尾","薄荷","纸笺","雾面"};
 for(int i=0;i<4;i++){
 int j=ids[i],c=Actual(themes[j],key);
 var dot=(Tile)B(card,names[i],8+81*i,31,77,60,()=>{Put(key,c);Redraw();});
 dot.Dot=true;dot.Swatch=c;dot.Selected=val==c;dot.BackColor=Soft;dot.Font=new Font(Font.FontFamily,9*fontScale);tip.SetToolTip(dot,labels[j]+"  #"+c.ToString("X6"));
 }
 L(card,"原色  #"+Actual(original,key).ToString("X6"),11,99,149,25,9);
 if(inherit)B(card,"继承",193,98,60,27,()=>{Put(key,Auto);Redraw();}).BackColor=Soft;
 B(card,"还原",261,98,64,27,()=>Borrow(key,original)).ForeColor=Mint;
 cursorY+=145;
 }
 // Use the same input, inline errors and keyboard actions for both dialogs.
 Form EntryDialog(string title,string label,string initial,string hint,int limit,Func<string,string> validate,Action<string> accept,bool colorPreview=false){
 var d=new Form{Text=title,Font=Font,AutoScaleMode=AutoScaleMode.None,BackColor=Surface,ForeColor=TextInk,
 StartPosition=FormStartPosition.CenterParent,FormBorderStyle=FormBorderStyle.FixedDialog,ShowInTaskbar=false,
 ClientSize=new Size(D(364),D(188)),MaximizeBox=false,MinimizeBox=false};
 d.HandleCreated+=(o,e)=>{int dark=night?1:0;DwmSetWindowAttribute(d.Handle,20,ref dark,sizeof(int));};
 L(d,label,20,14,322,26,11,true);
 var field=Place(d,new Sheet{BackColor=Surface},19,46,326,40);
 var input=Place(field,new TextBox{Text=initial,MaxLength=limit,BorderStyle=BorderStyle.None,
 AccessibleName=label,BackColor=Paper,ForeColor=TextInk},12,9,colorPreview?268:302,24);
 input.Top=(field.Height-input.Height)/2;
 var help=L(d,hint,20,90,324,34,9);
 bool invalid=false;
 field.Paint+=(o,e)=>{
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;
 using(var path=Round(new RectangleF(1,1,field.Width-2,field.Height-2),D(8)))
 using(var pen=new Pen(invalid?Danger:input.Focused?Mint:Edge,Math.Max(1,scale)))
 using(var brush=new SolidBrush(Paper)){g.FillPath(brush,path);g.DrawPath(pen,path);}
 int sample;
 if(colorPreview&&ParseHex(input.Text.Trim(),out sample)){
 var circle=new Rectangle(field.Width-D(32),(field.Height-D(20))/2,D(20),D(20));
 using(var fill=new SolidBrush(Hex(sample)))
 using(var outline=new Pen(Edge,Math.Max(1,scale))){g.FillEllipse(fill,circle);g.DrawEllipse(outline,circle);}
 }
 };
 input.GotFocus+=(o,e)=>field.Invalidate();input.LostFocus+=(o,e)=>field.Invalidate();
 input.TextChanged+=(o,e)=>{invalid=false;help.Text=hint;help.ForeColor=Muted;field.Invalidate();};
 var cancel=B(d,"取消",142,134,92,34,()=>d.DialogResult=DialogResult.Cancel);
 d.CancelButton=cancel;
 d.AcceptButton=B(d,"确定",244,134,100,34,()=>{
 string value=input.Text.Trim();string error=validate(value);
 if(error!=null){invalid=true;help.ForeColor=Danger;help.Text=error;input.Focus();field.Invalidate();return;}
 accept(value);d.DialogResult=DialogResult.OK;
 },true);
 d.Shown+=(o,e)=>{input.Focus();input.SelectAll();};
 return d;
 }
 static bool ParseHex(string text,out int value){
 value=0;if(text.StartsWith("#"))text=text.Substring(1);
 return text.Length==6&&int.TryParse(text,System.Globalization.NumberStyles.AllowHexSpecifier,null,out value);
 }
 void EditHex(string key){
 int color=0;
 using(var dialog=EntryDialog("输入颜色","十六进制颜色","#"+Actual(current,key).ToString("X6"),"六位颜色值，例如 #6554C0",7,
 text=>ParseHex(text,out color)?null:"请输入六位十六进制颜色值。",text=>Put(key,color),true)){
 if(dialog.ShowDialog(this)==DialogResult.OK)Redraw();
 }}
 void ResetGroup(){if(page==0||page==8||page==MixerPage||page==AppearancePage){source.SelectedIndex=0;Mix(0,original);return;}
 if(page==4&&section>=0){foreach(string k in new[]{"heading_size","heading_color","heading_bold"})Put(k+":"+level,ValueOrBool(defaults,k,level));Redraw();}
 else if(page==5){foreach(string k in Keys[5].Split(' '))if((section==1&&!k.StartsWith("code")&&!k.StartsWith("quote"))||(section==2&&k.StartsWith("quote"))||(section==3&&k.StartsWith("code")))Put(k,defaults[k]);Redraw();}
 else Mix(page,defaults);
 }
 object ValueOrBool(Map a,string k,int i){return ((System.Collections.IList)a[k])[i];}
 void Navigate(int i,int group,bool preserve){
 section=group;palette="";page=i;hit=i==4?11+level:i==5?(group==2?24:group==3?23:20):0;
 Rebuild();
 if(preserve)RefreshNote();
 else mode.SelectedIndex=i==6?2:i==4?(level==1||level==2?1:3):i==5?1:0;
 }
 void SelectTab(int i){Navigate(i,i==5?1:0,false);}
 void ChangeLook(){
 night=!night;Colors();ThemeFrame();int oldIndex=index,oldMode=mode.SelectedIndex;
 SuspendLayout();busy=true;var previous=picture.Image;while(Controls.Count>0)Controls[0].Dispose();
 if(previous!=null)previous.Dispose();nav.Clear();Build();Library();index=Math.Min(oldIndex,labels.Count-1);
 source.SelectedIndex=index;mode.SelectedIndex=oldMode;Rebuild();RefreshNote();ResumeLayout();
 }
 void Rule(int y){
 Place(fields,new Panel{BackColor=Edge},0,y,344,1);
 }
 void PaperColor(int color){
 Put("bg",color);Put("kind",0);
 if(I("opacity")==0)Put("opacity",100);
 Rebuild();
 }
 void Overview(){
 L(fields,"纸张颜色",0,2,186,30,11,true);
 var custom=B(fields,"自定义颜色…",233,1,111,30,()=>{
 using(var dialog=new ColorDialog{FullOpen=true,Color=Hex(I("bg"))})
 if(dialog.ShowDialog(this)==DialogResult.OK)PaperColor(dialog.Color.ToArgb()&0xffffff);
 });
 custom.BackColor=Surface;custom.ForeColor=Mint;
 int[] colors={0xfff9ed,0xffefb2,0xdaf4e6,0xdeeeff,0xffe5e5,0xece3fd,0xe8e9ee};
 if(I("kind")==0&&!colors.Contains(I("bg")))colors[6]=I("bg");
 for(int j=0;j<colors.Length;j++){
 int c=colors[j];
 var chip=(Tile)B(fields,"",j*50,39,44,46,()=>PaperColor(c));
 chip.Swatch=c;chip.Dot=true;chip.Selected=I("kind")==0&&I("bg")==c;
 chip.AccessibleName="纯色纸张 #"+c.ToString("X6");tip.SetToolTip(chip,chip.AccessibleName);
 }
 Rule(104);
 OverviewSlider("radius","圆角",40,"px",119);
 Rule(207);
 OverviewSlider("opacity","不透明度",100,"%",222);
 Rule(310);
 L(fields,"阴影",0,325,180,29,11,true);
 string[] names={"关闭","轻柔","明显"};
 for(int i=0;i<3;i++){
 int value=i;
 var choice=(Tile)B(fields,names[i],i*116,362,112,37,()=>{
 if(I("depth")==value)return;
 Put("depth",value);Redraw();
 var selected=fields.Controls["depth"+value];if(selected!=null)selected.Focus();
 });
 choice.Name="depth"+i;choice.AccessibleName="阴影 · "+names[i];
 choice.Selected=I("depth")==i;choice.Outline=true;
 choice.BackColor=choice.Selected?Soft:Surface;choice.ForeColor=choice.Selected?Mint:TextInk;
 }
 Rule(420);
 L(fields,"组件混搭",0,436,140,28,11,true);
 var more=B(fields,"全部组件  ›",229,435,115,30,()=>SelectTab(MixerPage));
 more.BackColor=Surface;more.ForeColor=Mint;
 cursorY=475;ComponentRow(1);
 }
 void OverviewSlider(string key,string label,int ceiling,string unit,int y){
 L(fields,label,0,y,180,29,11,true);
 var value=ValueField(key,label,0,ceiling,249,y+34,62);
 SliderTrack(value,y+34,key,0,231);
 L(fields,unit,318,y+34,30,30,10);
 }
 void MoreActions(Control sender){
 var menu=Choices(sender,false);
 Action<Action> run=action=>{try{Gesture(action);}catch(Exception ex){MessageBox.Show(this,ex.Message,"轻笺");}};
 menu.Items.Add("另存为主题…",null,(o,e)=>run(SaveAs));
 menu.Items.Add("资源中心…",null,(o,e)=>run(()=>OpenResources(false)));
 menu.Items.Add("内容版式…",null,(o,e)=>run(()=>OpenResources(true)));
 menu.Closed+=(o,e)=>menu.Dispose();
 menu.Show(sender,new Point(0,0),ToolStripDropDownDirection.AboveRight);
 }
 void NativeAction(int id){
 if(id==47&&MessageBox.Show(this,"更改轻笺的开机启动设置？","轻笺",MessageBoxButtons.OKCancel)!=DialogResult.OK)return;
 if(Rpc(id)!=1)
 throw new Exception("便签已关闭，请重新打开设置中心。");
 if(!IsDisposed)Rebuild();
 }
 void ActionRow(string title,string detail,int id){
 L(fields,title,0,cursorY,218,27,10,true);
 L(fields,detail,0,cursorY+28,232,27,9);
 B(fields,id>=40&&id<=42?"修改…":"打开…",241,cursorY+9,92,34,()=>NativeAction(id));
 cursorY+=71;
 }
 void GlobalPage(){
 Map state;
 try{state=Fetch(39);}catch(Exception){Help("无法连接原便签，请关闭设置中心后重新打开。");return;}
 Help("此页操作单独生效。底部按钮仅控制便签外观。");
 if(page==PreferencesPage){
 ActionRow("新建默认值和吸附","尺寸、置顶、Markdown、吸附",48);
 bool enabled=(bool)state["startup"];
 L(fields,"登录 Windows 时启动",0,cursorY,226,33,10,true);
 B(fields,enabled?"关闭启动":"开启启动",236,cursorY,98,33,()=>NativeAction(47));
 cursorY+=55;
 Help("调整外观后点「设为新建默认」，仅影响以后新建的便签。");

 }else if(page==ShortcutPage){
 ActionRow("快速记录",(string)state["capture"],40);
 ActionRow("显示或隐藏全部",(string)state["show"],41);
 ActionRow("搜索便签",(string)state["search"],42);
 Help("编辑时按 Ctrl+B 加粗、Ctrl+I 斜体。普通 Markdown 正文用 Ctrl+Shift+P 切换实时预览。");
 }else{
 ActionRow("回收站","查看或恢复删除的便签",43);
 ActionRow("历史版本","查看已有的自动快照",44);
 ActionRow("导出全部便签","选择备份位置",45);
 ActionRow("从备份恢复","先选择备份，再确认恢复",46);
 }
 }
 void OpenResources(bool layouts){
 if(stale&&MessageBox.Show(this,"应用资源可能替换当前搭配。要继续打开资源中心吗？","轻笺",MessageBoxButtons.OKCancel)!=DialogResult.OK)return;
 if(Resources(layouts,false))Close();
 }
 void Build(){
 BackColor=Surface;ForeColor=TextInk;
 rail=Place(this,new Sheet{BackColor=Paper},0,0,176,600);
 string[] icons={"\uE8B9","\uEB9F","\uE8A1","\uE8D2","\uE943","","\uE73A","\uE713","\uE80A","\uE8FD","\uE8F1","\uE790","\uE713","\uE765","\uE74C"};
 int[] order={AppearancePage,3,2,4,6,8,0,MixerPage,1,9,7,PreferencesPage,ShortcutPage,DataPage};
 string[] groups={"便签外观","个性化","应用"};
 for(int n=0;n<3;n++){
 int y=new[]{4,201,429}[n];
 if(n!=0)Place(rail,new Panel{BackColor=Edge},17,y,142,1);
 L(rail,groups[n],19,y+3,137,25,9,true).ForeColor=Muted;
 }
 for(int i=0;i<Names.Length;i++){
 int k=i,pos=Array.IndexOf(order,i);
 int y=33+Math.Max(0,pos)*32+(pos>=5?38:0)+(pos>=11?36:0);
 var btn=(Tile)B(rail,Names[i],10,y,156,31,()=>SelectTab(k));
 btn.Icon=icons[i];btn.TextAlign=ContentAlignment.MiddleLeft;btn.AccessibleName=Names[i];
 btn.TabIndex=pos<0?order.Length:pos;nav.Add(btn);btn.Visible=pos>=0;
 }
 Place(this,new Panel{BackColor=Edge},176,0,1,600);
 Place(rail,new Panel{BackColor=Edge},17,562,142,1);
 undo=B(rail,"撤销",9,566,78,30,()=>Travel(false));redo=B(rail,"重做",89,566,78,30,()=>Travel(true));
 ((Tile)undo).Icon="\uE7A7";((Tile)redo).Icon="\uE7A6";
 tip.SetToolTip(undo,"撤销  Ctrl+Z");tip.SetToolTip(redo,"重做  Ctrl+Y");
 caption=L(this,"外观",204,13,211,40,17,true);
 reset=B(this,"重置本组",438,18,109,30,ResetGroup);reset.BackColor=Surface;reset.ForeColor=Mint;
 source=Combo(this,204,61,217,new[]{"主题"},0,i=>{index=i;if(page==0||page==8)Rebuild();});
 use=B(this,"套用到本组",430,60,118,32,()=>{if(page==8||page==0||page==MixerPage)ApplySet(themes[index]);else Mix(page,themes[index]);});
 fields=Place(this,new Sheet{AutoScroll=true,BackColor=Surface},204,106,370,483);
 var pane=Place(this,new Sheet{BackColor=PreviewTone},578,17,428,566);
 pane.Paint+=(o,e)=>{
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;
 g.Clear(Surface);
 using(var shape=Round(new RectangleF(0,0,pane.Width-1,pane.Height-1),D(12)))
 using(var fill=new SolidBrush(PreviewTone))g.FillPath(fill,shape);
 };
 L(pane,"实时预览",20,12,161,40,13,true);
 source.Prefix="来源   ";mode=Combo(pane,231,17,177,new[]{"当前便签","Markdown 示例","待办示例","标题层级示例"},0,i=>RefreshNote());
 mode.AccessibleName="预览内容";source.AccessibleName="借用主题";
 stage=Place(pane,new Sheet{BackColor=PreviewTone},8,56,412,403);stage.Paint+=DrawStage;
 picture=Place(stage,new PreviewSurface(),0,0,326,338);
 picture.MouseDown+=DragStart;picture.MouseMove+=DragMove;picture.MouseUp+=(a,b)=>DragEnd();picture.MouseCaptureChanged+=(a,b)=>{if(!picture.Capture)DragEnd();};picture.MouseClick+=Pick;picture.Paint+=Outline;
 var scene=B(pane,"预览底图",61,466,106,32,()=>{backdrop=(backdrop+1)%3;stage.Invalidate(true);});
 scene.BackColor=Surface;
 var minus=B(pane,"−",180,466,40,32,()=>SetZoom(zoom-10));
 zoomText=B(pane,"100%",222,466,82,32,()=>SetZoom(100));
 var plus=B(pane,"＋",306,466,40,32,()=>SetZoom(zoom+10));SetZoom(requestedZoom);
 minus.AccessibleName="缩小预览";plus.AccessibleName="放大预览";zoomText.AccessibleName="还原预览大小";
 minus.BackColor=plus.BackColor=zoomText.BackColor=Surface;
 status=L(pane,"",19,513,266,32,9);
 repair=B(pane,"调整对比度",288,513,122,32,Repair);
 repair.BackColor=Surface;repair.ForeColor=Mint;repair.Visible=false;
 Place(this,new Panel{BackColor=Edge},0,600,1024,1);
 Tile more=null;more=(Tile)B(this,"更多操作",16,615,121,35,()=>MoreActions(more));
 more.Icon="\uE712";more.BackColor=Surface;
 tip.SetToolTip(more,"另存为主题、资源中心和内容版式");
 changeCount=L(this,"",158,614,355,36,9);
 var def=(Tile)B(this,"设为新建默认",609,614,139,36,()=>{Write(Path.Combine(root,"..","default.json"),current,true);status.Text="已设为新便签默认样式";});
 tip.SetToolTip(def,"仅影响以后新建的便签");
 var cancel=(Tile)B(this,"取消",761,614,92,36,Close);
 cancel.Outline=def.Outline=true;cancel.BackColor=def.BackColor=Surface;
 apply=B(this,"应用到此便签",866,613,140,38,ApplyNow,true);
 foreach(Control child in Controls)child.Top+=D(HeaderHeight);
 FrameControls();
 Counts();
 }
 const int MixerPage=10,AppearancePage=11,PreferencesPage=12,ShortcutPage=13,DataPage=14;
 static readonly string[] Names={"主题库","背景","标题栏","正文","Markdown","行内样式","待办","工具栏","样式库","布局装饰","组件混搭","外观","全局设置","快捷键","数据管理"};
 static readonly string[] Keys={"","kind bg end opacity veil angle fit image depth edge line radius pad","bar decoration align divider bar_bg title_ink title_face title_size title_bold title_italic accent","face size ink bold italic gap paragraph shadow density","heading_size heading_color heading_bold","strong em highlight quote quote_bg code code_bg code_face code_radius quote_line","check_shape check_color done_ink done_strike progress progress_color progress_width","tools tool_ink reverse","","layout shape fastener cover cover_height sticker sticker_file sticker_angle sticker_size sticker_x sticker_y sticker_alpha"};
 readonly Timer timer=new Timer{Interval=100};
 readonly List<Button> nav=new List<Button>();
 readonly List<Map> themes=new List<Map>();
 readonly List<string> paths=new List<string>();
 readonly List<string> labels=new List<string>();
 Panel fields;Button use,repair;Label status,caption;SelectButton source,mode;PreviewSurface picture;int page,cursorY;float scale;
 bool busy,stale;int index;float fontScale=1;
 int D(int n){return (int)Math.Round(n*scale);}
 int Rpc(int cmd){return (int)SendMessage(note,32768+91,(IntPtr)cmd,(IntPtr)pid);}
 Map Fetch(int cmd){int n=Rpc(cmd);if(n<=0)throw new Exception("请从便签的右键菜单打开设置中心。");byte[] b=new byte[n];view.ReadArray(0,b,0,n);return json.Deserialize<Map>(Encoding.UTF8.GetString(b));}
 Map Clone(Map a){return json.Deserialize<Map>(json.Serialize(a));}
 bool Push(int cmd){
 var bytes=Encoding.UTF8.GetBytes(json.Serialize(current)+"\0");
 if(bytes.Length>65536)throw new Exception("主题文件过大。");
 view.WriteArray(0,bytes,0,bytes.Length);
 int reply=Rpc(cmd);
 if(reply==-1)throw new IOException("保存失败，未应用更改。请检查磁盘空间、目录权限或文件占用后重试。");
 return reply==1;
 }
 void RefreshNote(){
 timer.Stop();if(busy)return;
 try{
 if(!Push(3+mode.SelectedIndex))throw new Exception("便签已关闭，请重新打开设置。");
 int w=view.ReadInt32(0),h=view.ReadInt32(4);
 if(w<1||h<1||w>1200||h>1400)throw new Exception("预览不可用。");
 var b=new Bitmap(w,h,PixelFormat.Format32bppPArgb);
 var data=b.LockBits(new Rectangle(0,0,w,h),ImageLockMode.WriteOnly,b.PixelFormat);
 var pixels=new byte[w*h*4];view.ReadArray(12,pixels,0,pixels.Length);Marshal.Copy(pixels,0,data.Scan0,pixels.Length);b.UnlockBits(data);
 ReadZones(12+w*h*4);var old=picture.Image;picture.Image=b;if(old!=null)old.Dispose();SetZoom(requestedZoom);picture.Invalidate();
 bool low=Low(I("ink"))||Low(I("title_ink"))||Low(I("strong"))||Enumerable.Range(0,6).Any(i=>Low(I("heading_color:"+i))); repair.Visible=low;
 bool failed=view.ReadInt32(8)==0;status.Text=failed?"图片无法读取，请检查素材路径":low?"文字与背景颜色接近":stale?"预览中 · 尚未应用":"点击预览可定位对应设置";status.ForeColor=failed||low?Hex(night?0xffc587:0x914509):Muted;
 }catch(Exception ex){status.Text=ex.Message;}
 }
 double Light(int c){
 Func<int,double> f=v=>{double t=(v&255)/255.0;return t<=0.04045?t/12.92:Math.Pow((t+0.055)/1.055,2.4);};
 return 0.2126*f(c>>16)+0.7152*f(c>>8)+0.0722*f(c);
 }
 bool Low(int c){if(c==Auto||I("kind")==4||I("opacity")<30)return false;double a=Light(I("bg")),b=Light(c);return (Math.Max(a,b)+0.05)/(Math.Min(a,b)+0.05)<3.5;}
 void Repair(){
 int contrast=Light(I("bg"))>0.18?0x171922:0xffffff;
 foreach(string k in new[]{"ink","done_ink","quote","strong","em","code","tool_ink","title_ink","accent","check_color","progress_color"})if(Low(I(k)))Put(k,contrast);
 for(int i=0;i<6;i++)if(Low(I("heading_color:"+i)))Put("heading_color:"+i,contrast);
 Rebuild();RefreshNote();
 }
 // One history entry per user gesture, even for a preset or a multi-field reset.
 int nesting; bool pending;
 void Gesture(Action act){
  nesting++;
  try{act();}finally{nesting--;if(nesting==0&&pending){pending=false;Changed();}}
 }
 void SyncPaperSource(){
 if(page!=AppearancePage)return;
 foreach(var choice in fields.Controls.OfType<SelectButton>()){
 if(!Equals(choice.Tag,1))continue;
 var options=labels.ToList();
 int value=ComponentOptions(1,options);
 choice.Items.Clear();choice.Items.AddRange(options);
 busy=true;
 try{choice.SelectedIndex=value;tip.SetToolTip(choice,choice.Items[value]);}
 finally{busy=false;}
 }
 }
 void Changed(){if(busy)return;if(nesting>0){pending=true;return;}SyncPaperSource();History();timer.Stop();timer.Start();}
 T Place<T>(Control parent,T c,int x,int y,int w,int h)where T:Control{
 c.SetBounds(D(x),D(y),D(w),D(h));parent.Controls.Add(c);return c;
 }
 Label L(Control a,string text,int x,int y,int w,int h,int size=10,bool bold=false){
 return Place(a,new DialogLabel{Text=text,ForeColor=bold?TextInk:Muted,TextAlign=ContentAlignment.MiddleLeft,Font=new Font(Font.FontFamily,size*fontScale,bold?FontStyle.Bold:FontStyle.Regular),AutoEllipsis=true},x,y,w,h);}
 Button B(Control parent,string text,int x,int y,int w,int height,Action click,bool primary=false){
 var b=Place(parent,new Tile{Text=text,FlatStyle=FlatStyle.Flat,BackColor=primary?Accent:Paper,ForeColor=primary?Color.White:TextInk,Cursor=Cursors.Hand},x,y,w,height);
 b.FlatAppearance.BorderSize=0;b.Click+=(a,e)=>{try{Gesture(click);}catch(Exception ex){MessageBox.Show(this,ex.Message,"轻笺");}};return b;
 }
 class SelectButton:Tile{
 public List<string> Items=new List<string>();public Action<int> Handler;
 public string Prefix="";int selected;
 public int SelectedIndex{
 get{return selected;}
 set{selected=value;Text=Prefix+Items[value];Invalidate();if(Handler!=null)Handler(selected);}
 }
 bool expanded;
 protected override void OnKeyDown(KeyEventArgs e){
 if(e.KeyCode==System.Windows.Forms.Keys.F4 || (e.Alt&&e.KeyCode==System.Windows.Forms.Keys.Down)){
 e.Handled=true;PerformClick();return;
 }
 base.OnKeyDown(e);
 }
 protected override void OnClick(EventArgs e){
 if(expanded||Items.Count==0)return;
 var menu=Choices(this,true);
 int width=Items.Aggregate(Width,(w,t)=>Math.Max(w,TextRenderer.MeasureText(t,Font).Width+Height*2));
 menu.MinimumSize=new Size(width,0);
 for(int n=0;n<Items.Count;n++){int i=n;
 var row=new ToolStripMenuItem(Items[n]){Checked=i==selected,AutoSize=false,Width=width,Height=Height};
 row.Click+=(a,b)=>SelectedIndex=i;menu.Items.Add(row);}
 menu.Closed+=(a,b)=>{expanded=false;if(!IsDisposed)Invalidate();menu.Dispose();};
 expanded=true;Invalidate();menu.Show(this,0,Height);
 }
 protected override void OnPaint(PaintEventArgs e){
 base.OnPaint(e);
 var g=e.Graphics;float u=Height/30f,x=Width-15*u,y=Height/2f,d=expanded?-1:1;
 using(var pen=new Pen(expanded?Mint:Muted,1.55f*u)){
 g.DrawLines(pen,new[]{new PointF(x-4.5f*u,y-d*2*u),new PointF(x,y+d*2*u),new PointF(x+4.5f*u,y-d*2*u)});
 if(expanded)using(var border=Round(new RectangleF(1,1,Width-2,Height-2),8*u))g.DrawPath(pen,border);
 }
 }
 }
 SelectButton Combo(Control p,int x,int y,int w,string[] options,int selected,Action<int> update){
 var c=Place(p,new SelectButton{BackColor=Surface,Outline=true,ForeColor=TextInk,TextAlign=ContentAlignment.MiddleLeft,Cursor=Cursors.Hand},x,y,w,30);
 c.Items.AddRange(options);c.SelectedIndex=Math.Max(0,Math.Min(selected,options.Length-1));
 c.Handler=i=>{if(!busy)Gesture(()=>update(i));};return c;
 }
 readonly HashSet<int> locked=new HashSet<int>();
 readonly List<int> styles=new List<int>();
 int firstStyle,styleEnd;
 static readonly string[] hints={"透光玻璃","朱红侧边条","深色夜读","透明文字","横线手账","折角图钉","海岸封面","猫咪相框","蕨叶插画","云边贴纸","日期清单","终端绿字"};
 void AddStyles(){
 styles.Clear();
 using(var stream=typeof(Studio).Assembly.GetManifestResourceStream("gallery.json"))
 using(var reader=new StreamReader(stream,Encoding.UTF8)){
 var catalog=json.Deserialize<Dictionary<string,Map>>(reader.ReadToEnd());
 // Night is also listed in the original theme library.
 int night=themes.Count;
 Add("夜海",Clone(catalog["夜海"]));
 firstStyle=themes.Count;
 foreach(var item in catalog){
 if(item.Key=="夜海"){styles.Add(night);continue;}
 styles.Add(themes.Count);
 Add(item.Key,Clone(item.Value));
 }
 styleEnd=themes.Count;
 }
 }
 // The background editor still borrows its whole page. Component rows can
 // independently borrow paper, frame and shadow without changing old JSON.
 const int FrameGroup=101,ShadowGroup=102;
 static readonly int[] MixGroups={1,2,3,FrameGroup,ShadowGroup,9,4,5,6,7};
 static readonly string[] FrameFields={"edge","line","radius","pad"};
 static readonly string[] ShadowFields={"depth"};
 static readonly string[] PaperFields=Keys[1].Split(' ').Except(FrameFields).Except(ShadowFields).ToArray();
 static string[] ComponentKeys(int group){
 if(group==1)return PaperFields;
 if(group==FrameGroup)return FrameFields;
 if(group==ShadowGroup)return ShadowFields;
 return Keys[group].Split(' ');
 }
 static string ComponentName(int group){
 switch(group){
 case FrameGroup:return "窗口边框";
 case ShadowGroup:return "窗口阴影";
 case 4:return "标题层级";
 case 5:return "行内样式";
 case 9:return "布局装饰";
 default:return Names[group];
 }}
 // Source names are hints only. A manual edit or undo must never leave a
 // misleading theme name on a row. No extra keys are written to the note.
 readonly Dictionary<int,string> componentSource=new Dictionary<int,string>();
 bool MatchesComponent(Map theme,string[] keys){
 foreach(string key in keys){
 var a=current[key];var b=theme[key];
 if(Equals(a,b))continue;
 var left=a as System.Collections.IList;var right=b as System.Collections.IList;
 if(left==null||right==null||!left.Cast<object>().SequenceEqual(right.Cast<object>()))return false;
 }
 return true;
 }
 int ComponentIndex(int group){
 var keys=ComponentKeys(group);string preferred;
 if(componentSource.TryGetValue(group,out preferred)){
 int saved=labels.IndexOf(preferred);
 if(saved>=0&&MatchesComponent(themes[saved],keys))return saved;
 }
 if(index>=0&&index<themes.Count&&MatchesComponent(themes[index],keys))return index;
 return themes.FindIndex(theme=>MatchesComponent(theme,keys));
 }
 Map UnlockedTheme(Map src){
 var next=Clone(src);
 foreach(int group in locked)foreach(string key in ComponentKeys(group))next[key]=current[key];
 return next;
 }
 // Keep the most recent import in each group selectable for this session.
 readonly Dictionary<int,Map> importedParts=new Dictionary<int,Map>();
 readonly Dictionary<int,string> importedNames=new Dictionary<int,string>();
 int ComponentOptions(int group,List<string> options){
 int selected=ComponentIndex(group);
 Map part;
 if(importedParts.TryGetValue(group,out part)){
 if(MatchesComponent(part,ComponentKeys(group))&&!componentSource.ContainsKey(group))selected=options.Count;
 options.Add("导入 · "+importedNames[group]);
 }
 if(selected<0){selected=options.Count;options.Add("自定义");}
 return selected;
 }
 void ToggleComponent(int group){
 if(!locked.Add(group))locked.Remove(group);
 Redraw();
 var next=fields.Controls["lock"+group];
 if(next!=null)next.Focus();
 }
 void ComponentRow(int group){
 int y=cursorY;cursorY+=page==MixerPage?39:42;
 string name=ComponentName(group);
 L(fields,name,0,y,87,30).ForeColor=TextInk;
 var options=labels.ToList();
 int selected=ComponentOptions(group,options);
 var choice=Combo(fields,90,y,212,options.ToArray(),selected,i=>{
 if(locked.Contains(group))return;
 Map data;
 if(i<themes.Count){data=themes[i];componentSource[group]=labels[i];}
 else if(i==themes.Count&&importedParts.TryGetValue(group,out data))componentSource.Remove(group);
 else return;
 var copy=Clone(data);
 foreach(string key in ComponentKeys(group))current[key]=copy[key];
 Changed();Redraw();
 });
 choice.Tag=group;choice.AccessibleName=name+"的来源";
 tip.SetToolTip(choice,name+" · "+options[selected]);
 var pin=(Tile)B(fields,"",310,y,34,30,()=>ToggleComponent(group));
 pin.Name="lock"+group;
 bool on=locked.Contains(group);
 pin.Icon=on?"\uE72E":"\uE785";pin.ForeColor=on?Mint:Muted;
 pin.BackColor=on?Soft:Surface;
 pin.AccessibleName=(on?"解锁":"锁定")+name;
 tip.SetToolTip(pin,on?"解锁"+name:"换整套时保留"+name);
 choice.Enabled=!on;
 }
 // Stable interchange identifiers, independent of the localized page names.
 static readonly string[] PartNames={"background","title","typography","frame","shadow","decoration","headings","inline","todo","toolbar"};
 int exportIndex;
 void MixPage(){
 int y=cursorY;cursorY+=45;
 foreach(int group in MixGroups)ComponentRow(group);
 var pick=Combo(fields,0,y,122,MixGroups.Select(ComponentName).ToArray(),exportIndex,i=>exportIndex=i);
 pick.AccessibleName="要导出的组件";
 tip.SetToolTip(pick,"选择要分享的组件，导出当前预览中的设置");
 B(fields,"导出组件",130,y,102,30,ExportPart);
 B(fields,"导入组件",240,y,104,30,ImportPart,true);
 L(fields,locked.Count==0?"点锁图标，切换整套时保留该组。":"已锁定 "+locked.Count+" 组。解锁后可更换来源或导入。",0,cursorY,350,28,9);
 }
 void ExportPart(){
 using(var d=new SaveFileDialog{Filter="轻笺组件|*.leafpart",FileName=ComponentName(MixGroups[exportIndex])}){
 if(d.ShowDialog(this)!=DialogResult.OK)return;
 if(!String.Equals(Path.GetExtension(d.FileName),".leafpart",StringComparison.OrdinalIgnoreCase))throw new InvalidDataException("请使用 .leafpart 扩展名。");
 Bundle(d.FileName,MixGroups[exportIndex]);status.Text="已导出"+ComponentName(MixGroups[exportIndex]);
 }}
 void ImportPart(){
 using(var d=new OpenFileDialog{Filter="轻笺组件|*.leafpart"}){
 if(d.ShowDialog(this)==DialogResult.OK)PreviewPart(d.FileName);
 }}
 void PreviewPart(string file){
 int group;
 var part=ReadBundle(file,true,out group);
 importedParts[group]=Clone(part);
 importedNames[group]=Path.GetFileNameWithoutExtension(file);
 foreach(string key in ComponentKeys(group))current[key]=part[key];
 componentSource.Remove(group);
 exportIndex=Array.IndexOf(MixGroups,group);
 Changed();Redraw();
 }
 void ApplySet(Map src){
 current=UnlockedTheme(src);Rebuild();Changed();
 }
 void Gallery(){
 L(fields,"选择一套样式，在右侧查看效果",0,0,350,25,9);
 for(int j=0;j<styles.Count;j++){
 int i=styles[j];var t=themes[i];
 var button=(Tile)B(fields,labels[i],(j%2)*175,31+j/2*50,167,45,()=>{
 source.SelectedIndex=i;ApplySet(themes[i]);RefreshNote();});
 button.Sample=true;button.Swatch=Actual(t,"accent");button.ForeColor=Hex((int)t["ink"]);button.BackColor=Hex((int)t["bg"]);
 button.Selected=index==i;button.Detail=hints[j];button.AccessibleDescription=hints[j];
 }
 L(fields,"切换整套时保留",0,337,222,26,10,true);
 L(fields,locked.Count==0?"未锁定":"已锁定 "+locked.Count+" 组",220,337,123,26,9).TextAlign=ContentAlignment.MiddleRight;
 string[] shortNames={"背景","标题栏","正文","边框","阴影","装饰","标题级","行内","待办","工具栏"};
 for(int j=0;j<MixGroups.Length;j++){
 int g=MixGroups[j];bool on=locked.Contains(g);
 var b=(Tile)B(fields,(on?"✓ ":"")+shortNames[j],j%5*70,370+j/5*35,64,30,()=>ToggleComponent(g));
 b.Name="lock"+g;b.Selected=on;
 b.AccessibleName=(on?"解锁":"锁定")+ComponentName(g);
 tip.SetToolTip(b,b.AccessibleName);
 if(on){b.BackColor=Soft;b.ForeColor=Mint;}
 }
 L(fields,"锁定与「组件混搭」同步，仅在本次设置中生效。",0,442,344,29,9);
 }
 void LayerPage(){
 Choice("layout","版式","经典","侧边色条","照片封面","相框","日期栏");
 Choice("shape","轮廓","圆角","撕边","折角","云边");
 Choice("fastener","顶部装饰","无","纸胶带","图钉");
 if(I("layout")==2||I("layout")==3){
 int y=Row("封面照片");
 B(fields,"选择图片",128,y,114,30,()=>PickAsset(false));
 B(fields,"内置",248,y,75,30,()=>{Put("cover","");Rebuild();});
 Number("cover_height","封面高度",36,360);
 }
 Choice("sticker","贴纸","无","蕨叶","小猫","本地图片");
 if(I("sticker")==3)B(fields,"选择 PNG / JPG",128,Row("贴纸文件"),195,30,()=>PickAsset(true));
 if(I("sticker")>0){
 Number("sticker_angle","旋转角度",0,359);Number("sticker_size","贴纸大小",16,320);Number("sticker_alpha","不透明度",0,100);
 Number("sticker_x","水平位置",0,100);Number("sticker_y","垂直位置",0,100);
 Help("在右侧预览拖动贴纸，靠近边缘或中心会自动吸附。");
 }else Help("切换版式保留正文。照片高度会随便签可用空间调整。");
 }
 void PickAsset(bool sticker){
 using(var d=new OpenFileDialog{Filter="本地图片|*.png;*.jpg;*.jpeg;*.bmp"}){
 if(d.ShowDialog(this)!=DialogResult.OK)return;
 Put(sticker?"sticker_file":"cover",d.FileName);
 if(sticker)Put("sticker",3);Rebuild();
 }}
 bool dragging,suppressPick;Point dragOrigin;int startX,startY;
 void DragStart(object sender,MouseEventArgs e){
 suppressPick=false;
 if(page!=9||e.Button!=MouseButtons.Left||I("sticker")==0||picture.Image==null)return;
 var zone=zones.FirstOrDefault(z=>z.Key==10);
 if(zone.Key!=10||!ScaleBox(zone.Value).Contains(e.Location))return;
 dragging=true;dragOrigin=e.Location;startX=I("sticker_x");startY=I("sticker_y");picture.Capture=true;
 }
 int Snap(int n){return n<3?0:n>97?100:Math.Abs(n-50)<=2?50:n;}
 void DragMove(object sender,MouseEventArgs e){
 if(!dragging)return;
 var zone=zones.FirstOrDefault(z=>z.Key==10);
 if(zone.Key!=10||picture.Image==null){DragEnd();return;}
 var b=ScaleBox(zone.Value);
 current["sticker_x"]=Snap(startX+100*(e.X-dragOrigin.X)/Math.Max(1,picture.Width-b.Width));
 current["sticker_y"]=Snap(startY+100*(e.Y-dragOrigin.Y)/Math.Max(1,picture.Height-b.Height));
 suppressPick=true;if(!timer.Enabled)timer.Start();
 }
 void DragEnd(){
 if(!dragging)return;
 dragging=false;if(Disposing||IsDisposed||picture.IsDisposed)return;
 picture.Capture=false;History();Redraw();RefreshNote();
 }

 void LibraryPage(){
 L(fields,"选择主题预览，应用后才会修改便签",0,cursorY,341,24,9);cursorY+=30;
 int visible=0;for(int i=0;i<themes.Count;i++){
 if(i>=firstStyle&&i<styleEnd)continue;int slot=visible++;int j=i;var a=themes[i];
 var b=(Tile)B(fields,labels[i],(slot%2)*175,cursorY+(slot/2)*51,167,45,()=>{
 source.SelectedIndex=j;ApplySet(themes[j]);});
 b.Sample=true;b.Swatch=Actual(a,"accent");b.Selected=j==index;b.Outline=true;b.BackColor=Hex((int)a["bg"]);b.ForeColor=Hex((int)a["ink"]);
 double light=Light((int)a["bg"]),ink=Light((int)a["ink"]);
 if((Math.Max(light,ink)+0.05)/(Math.Min(light,ink)+0.05)<3.5)b.ForeColor=light>0.18?Color.Black:Color.White;
 tip.SetToolTip(b,labels[j]);
 }
 cursorY+=((visible+1)/2)*51+4;
 L(fields,"按组混搭",0,cursorY,280,28,10,true);cursorY+=30;
 for(int j=1;j<8;j++){
 int n=j;string name=j==4?"标题层级":Names[j];
 B(fields,name,((j-1)%4)*87,cursorY+((j-1)/4)*36,81,30,()=>{Mix(n,themes[index]);mode.SelectedIndex=n==6?2:n==4?3:n==5?1:0;});
 }
 cursorY+=79;
 }

 int Row(string text,string key=null){
 int y=cursorY;var l=L(fields,text,0,y,104,30);l.ForeColor=TextInk;
 if(key!=null){
 l.Cursor=Cursors.Hand;
 var menu=Choices(l,false);
 menu.Items.Add("仅借用所选主题的这一项",null,(a,e)=>Borrow(key,themes[index]));
 menu.Items.Add("恢复打开时的值",null,(a,e)=>Borrow(key,original));
 menu.Items.Add("恢复默认值",null,(a,e)=>Borrow(key,defaults));
 l.MouseEnter+=(a,e)=>{l.ForeColor=Mint;l.BackColor=Soft;};
 l.MouseLeave+=(a,e)=>{l.ForeColor=TextInk;l.BackColor=Surface;};
 l.MouseUp+=(a,e)=>menu.Show(l,0,l.Height);
 l.Disposed+=(a,e)=>menu.Dispose();
 }
 Place(fields,new Panel{BackColor=Blend(Surface,Edge,158)},0,y+36,330,1);cursorY+=43;return y;
 }
 void Borrow(string key,Map from){
 var k=key.Split(':');object value=from[k[0]];
 if(k.Length==2)value=((System.Collections.IList)value)[int.Parse(k[1])];
 Put(key,value);int y=-fields.AutoScrollPosition.Y;Rebuild();fields.AutoScrollPosition=new Point(0,y);
 }
 object Get(string key){var k=key.Split(':');return k.Length==1?current[key]:((System.Collections.IList)current[k[0]])[int.Parse(k[1])];}
 int I(string k){return Convert.ToInt32(Get(k));}
 void Put(string key,object val){var k=key.Split(':');if(k.Length==1)current[key]=val;else ((System.Collections.IList)current[k[0]])[int.Parse(k[1])]=val;Changed();}
 void Choice(string key,string label,params string[] values){
 var y=Row(label,key);var choice=Combo(fields,128,y+1,195,values,I(key),v=>{
 if(key=="kind"){
 if(v==1){Put("opacity",0);Put("ink",0xffffff);Put("shadow",true);}
 else if(v==2){Put("opacity",76);Put("bg",0x173c49);Put("ink",0xf6ffff);}
 else if(I("kind")==1)Put("opacity",100);
 }
 Put(key,v);if(key=="kind"||key=="layout"||key=="sticker")BeginInvoke(new Action(Rebuild));});choice.AccessibleName=label;}
 // Clip only the native chrome. The system edit control retains IME, keyboard and wheel handling.
 Sheet EditArea(int x,int y,int width,int height){
 var area=Place(fields,new Sheet{BackColor=Paper},x,y,width,height);
 area.Enter+=(a,b)=>area.Invalidate();
 area.Leave+=(a,b)=>area.Invalidate();
 area.Paint+=(a,e)=>{
 if(area.ContainsFocus)using(var brush=new SolidBrush(Mint))e.Graphics.FillRectangle(brush,0,area.Height-D(2),area.Width,D(2));
 };
 return area;
 }
 // Dragging a percentage previews the numeric value. Commit only once on
 // release so a single Ctrl+Z restores the starting value.
 void SliderTrack(NumericUpDown n,int y,string key,int x0,int width){
 var track=Place(fields,new Sheet{BackColor=Surface,Cursor=Cursors.Hand,Name=key+"Track"},x0,y,width,30);
 int inset=D(10),length=Math.Max(1,track.Width-2*inset);
 bool drag=false;
 Action<int> move=x=>{n.Value=Math.Max(n.Minimum,Math.Min(n.Maximum,n.Minimum+Math.Round((x-inset)*(n.Maximum-n.Minimum)/length)));};
 track.MouseDown+=(o,e)=>{if(e.Button!=MouseButtons.Left)return;n.Focus();drag=true;track.Capture=true;move(e.X);};
 track.MouseMove+=(o,e)=>{if(drag)move(e.X);};
 track.MouseUp+=(o,e)=>{if(drag&&e.Button==MouseButtons.Left){move(e.X);track.Capture=false;}};
 track.MouseCaptureChanged+=(o,e)=>{
 if(!drag||track.Capture)return;
 drag=false;if(!n.IsDisposed&&!busy)Changed();
 };
 n.ValueChanged+=(o,e)=>{
 track.Invalidate();
 if(!drag){Put(key,(int)n.Value);return;}
 // Sample the current value at preview speed, then record one undo step on release.
 current[key]=(int)n.Value;
 if(!timer.Enabled)timer.Start();
 };
 track.Paint+=(o,e)=>{
 var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;
 float u=track.Height/30f,yc=track.Height/2f,x=inset+(float)((n.Value-n.Minimum)/(n.Maximum-n.Minimum))*length;
 using(var edge=new Pen(Edge,4*u)){edge.StartCap=edge.EndCap=LineCap.Round;g.DrawLine(edge,inset,yc,inset+length,yc);}
 if(x>inset)using(var fill=new Pen(Mint,4*u)){fill.StartCap=LineCap.Round;g.DrawLine(fill,inset,yc,x,yc);}
 if(drag||n.ContainsFocus)using(var halo=new SolidBrush(Soft))g.FillEllipse(halo,x-10*u,yc-10*u,20*u,20*u);
 using(var ring=new Pen(Mint,(drag?2f:1.5f)*u))
 using(var face=new SolidBrush(Surface)){
 g.FillEllipse(face,x-7*u,yc-7*u,14*u,14*u);g.DrawEllipse(ring,x-7*u,yc-7*u,14*u,14*u);
 }
 };
 n.Enter+=(o,e)=>track.Invalidate();n.Leave+=(o,e)=>track.Invalidate();
 }
 NumericUpDown ValueField(string key,string label,int min,int max,int left,int y,int width){
 var frame=Place(fields,new Sheet{BackColor=Surface},left,y,width,30);
 var holder=Place(frame,new Sheet{BackColor=Surface},5,4,width-10,22);
 var n=Place(holder,new NumericUpDown{AccessibleName=label,ForeColor=TextInk,BackColor=Surface,
 Minimum=min,Maximum=max,Value=Math.Min(max,Math.Max(min,I(key))),
 BorderStyle=BorderStyle.None,TextAlign=HorizontalAlignment.Center},0,0,width-10,22);
 n.Width=holder.Width+SystemInformation.VerticalScrollBarWidth;
 n.Top=Math.Max(0,(holder.Height-n.Height)/2);
 n.Enter+=(o,e)=>frame.Invalidate();n.Leave+=(o,e)=>frame.Invalidate();
 frame.Paint+=(o,e)=>{
 e.Graphics.SmoothingMode=SmoothingMode.AntiAlias;
 using(var outline=Round(new RectangleF(1,1,frame.Width-2,frame.Height-2),D(6)))
 using(var pen=new Pen(frame.ContainsFocus?Mint:Edge,frame.ContainsFocus?1.5f*scale:scale))e.Graphics.DrawPath(pen,outline);
 };
 n.Name=key+"Value";return n;
 }
 void Number(string key,string label,int min,int max){
 int y=Row(label,key);
 bool percent=min==0&&max==100;
 int left=percent?250:162,width=percent?50:66;
 var n=ValueField(key,label,min,max,left,y,width);
 if(percent){
 SliderTrack(n,y,key,128,118);
 L(fields,"%",302,y,25,30,9);
 return;
 }
 var minus=B(fields,"−",128,y,32,30,n.DownButton);
 var plus=B(fields,"＋",230,y,32,30,n.UpButton);
 minus.ForeColor=plus.ForeColor=Mint;minus.BackColor=plus.BackColor=Soft;
 minus.AccessibleName="减小"+label;plus.AccessibleName="增大"+label;
 L(fields,key=="sticker_angle"?"°":"px",273,y,50,30,9);
 Action limits=()=>{minus.Enabled=n.Value>min;plus.Enabled=n.Value<max;};
 limits();
 n.ValueChanged+=(a,e)=>{limits();Put(key,(int)n.Value);};
 }
 void Toggle(string key,string label){
 int y=Row(label,key);var c=Place(fields,new Switch{Checked=(bool)Get(key),AccessibleName=label},125,y,46,30);c.CheckedChanged+=(a,e)=>Put(key,c.Checked);
 }
 void Family(string key,string label){
 int y=Row(label,key);
 var holder=EditArea(128,y+1,162,28);
 var clip=Place(holder,new Sheet{BackColor=Paper},6,3,151,22);
 var c=Place(clip,new ComboBox{AccessibleName=label,FlatStyle=FlatStyle.Flat,BackColor=Paper,
 ForeColor=TextInk,MaxDropDownItems=10,DrawMode=DrawMode.OwnerDrawFixed,
 ItemHeight=D(23),DropDownWidth=D(215)},0,0,162,28);
 c.Width=clip.Width+SystemInformation.VerticalScrollBarWidth+D(5);
 c.Left=-D(2);c.Top=(clip.Height-c.Height)/2+D(2);
 c.DrawItem+=(sender,e)=>{
 if(e.Index<0)return;
 bool selected=(e.State&DrawItemState.Selected)!=0;
 using(var b=new SolidBrush(selected?Soft:Paper))e.Graphics.FillRectangle(b,e.Bounds);
 var r=e.Bounds;r.Inflate(-D(6),0);
 DialogText.Draw(e.Graphics,c.Items[e.Index].ToString(),c.Font,r,selected?Mint:TextInk,
 TextFormatFlags.SingleLine|TextFormatFlags.VerticalCenter|TextFormatFlags.NoPrefix|TextFormatFlags.EndEllipsis);
 };
 var arrow=(Tile)B(fields,"",291,y,32,30,()=>{c.Focus();c.DroppedDown=true;});
 arrow.Icon="\uE70D";arrow.AccessibleName="选择"+label;arrow.ForeColor=Muted;
 const string inherit="跟随正文";
 bool title=key=="title_face";
 if(title)c.Items.Add(inherit);
 c.Items.AddRange(FontFamily.Families.Where(f=>!f.Name.StartsWith("@")).Select(f=>f.Name).ToArray());
 string face=(string)Get(key);
 c.Text=title&&face==""?inherit:face;
 c.TextChanged+=(a,e)=>Put(key,title&&c.Text==inherit?"":c.Text);
 }
 void Help(string text){L(fields,text,0,cursorY,318,45,9);cursorY+=55;}
 void Rebuild(){
 busy=true;fields.SuspendLayout();fields.AutoScrollPosition=Point.Empty;while(fields.Controls.Count>0)fields.Controls[0].Dispose();
 cursorY=2;caption.Text=page==5?"Markdown":Names[page];
 bool global=page>=PreferencesPage,overview=page==AppearancePage;
 source.Visible=use.Visible=!global&&!overview;reset.Visible=!global;
 fields.Top=D(HeaderHeight+(global||overview?62:106));
 fields.Height=D(global||overview?527:483);
 reset.Text=page==4&&section>=0?"重置 H"+(level+1):(page==0||page>=8&&page!=9)?"恢复原样":"重置本组";
 use.Text=(page==0||page>=8&&page!=9)?"整套试用":page==4?"借用标题组":page==5?"借用行内组":"借用本组";
 for(int i=0;i<nav.Count;i++){bool active=i==(page==5?4:page);((Tile)nav[i]).Selected=active;nav[i].BackColor=active?Soft:Paper;nav[i].ForeColor=active?Mint:TextInk;}
 switch(page){
 case MixerPage:MixPage();break;
 case AppearancePage:Overview();break;
 case PreferencesPage:case ShortcutPage:case DataPage:GlobalPage();break;
 case 8:Gallery();break;
 case 9:LayerPage();break;
 case 0:LibraryPage();
 B(fields,"导入主题",0,cursorY,167,31,Import);
 B(fields,"导出当前搭配",175,cursorY,167,31,Export);
 cursorY+=37;
 bool local=paths[index]!=null;
 B(fields,local&&File.Exists(paths[index]+".star")?"取消收藏":"收藏主题",0,cursorY,167,31,Favorite).Enabled=local;
 B(fields,"重命名主题",175,cursorY,167,31,Rename).Enabled=local;
 break;
 case 1:
 Choice("kind","背景类型","纯色","透明","透光玻璃","双色渐变","图片","横线纸","方格纸","牛皮纸");
 Colour("bg","底色",false);Number("opacity","不透明度",0,100);
 Colour("end","渐变终点",false);
 Combo(fields,128,Row("渐变方向","angle")+1,195,new[]{"水平","右下","垂直","左下"},I("angle")/45,v=>Put("angle",v*45));
 B(fields,"选择背景图片…",128,Row("本地图片","image"),195,30,()=>{using(var d=new OpenFileDialog{Filter="图片|*.png;*.jpg;*.jpeg;*.bmp"})if(d.ShowDialog(this)==DialogResult.OK){Put("image",d.FileName);Put("kind",4);Rebuild();}});
 Choice("fit","图片适配","填充","适应","拉伸","平铺");Number("veil","图片遮罩",0,100);
 Number("radius","圆角",0,40);Number("edge","边框宽度",0,4);Colour("line","边框颜色",false);Number("pad","内边距",6,32);Choice("depth","阴影","关","柔和","明显");break;
 case 2:Family("title_face","字体");Number("title_size","字号",11,24);Toggle("title_bold","加粗");Toggle("title_italic","斜体");Colour("title_ink","文字颜色");Colour("bar_bg","标题底色");Number("bar","标题栏高度",32,56);Choice("decoration","装饰","圆点","竖线","无");Colour("accent","强调色");Choice("align","对齐","靠左","居中","靠右");Toggle("divider","分隔线");break;
 case 3:B(fields,"只借用字体与间距",0,cursorY,323,33,()=>{foreach(var key in new[]{"face","bold","italic","gap","paragraph","size"})Put(key,themes[index][key]);Rebuild();});cursorY+=46;Choice("density","分区疏密","紧凑","标准","舒展");Family("face","字体");Number("size","字号",12,36);Colour("ink","文字颜色",false);Toggle("bold","粗体");Toggle("italic","斜体");Number("gap","行间距",0,28);Number("paragraph","段间距",0,28);Toggle("shadow","文字阴影");break;
 case 4:case 5:Markdown();break;
 case 6:Choice("check_shape","复选框","圆角方形","圆形","直角方形");Colour("check_color","复选框颜色");Colour("done_ink","已完成文字");Toggle("done_strike","完成划线");Choice("progress","进度显示","隐藏","文字和进度条","仅文字");Colour("progress_color","进度条颜色");Number("progress_width","进度条高度",1,8);Help("复选框和进度条用于独立待办模式。");break;
 case 7:Choice("tools","显示方式","常驻","悬浮显示","隐藏");Colour("tool_ink","图标颜色");Toggle("reverse","交换置顶与＋");Help("预览展示鼠标悬浮状态。隐藏工具栏后仍可右键打开设置。");break;
 }
 fields.ResumeLayout(true);busy=false;
 }

 Map Preset(int bg,int ink,int accent,string face,int kind){
 var a=Clone(defaults);a["bg"]=bg;a["ink"]=ink;a["accent"]=accent;a["face"]=face;a["kind"]=kind;
 a["quote"]=accent;a["strong"]=accent;a["code_bg"]=accent;a["divider"]=true;
 a["heading_color"]=Enumerable.Repeat((object)accent,6).ToArray();return a;
 }
 void Add(string label,Map data,string file=null){themes.Add(data);labels.Add(label);paths.Add(file);}
 void Library(string select=null){
 busy=true;themes.Clear();labels.Clear();paths.Clear();
 Add("打开时的搭配",Clone(original));Add("极简纸笺",Clone(defaults));
 var sky=Preset(0x143448,0xeff9ff,0x88e6d3,"Microsoft YaHei UI",2);sky["opacity"]=76;sky["check_shape"]=1;sky["line"]=0x83b9cd;sky["edge"]=1;Add("雾面玻璃",sky);
 var read=Preset(0xfffdf5,0x33352d,0x88522c,"SimSun",0);read["title_face"]="KaiTi";read["gap"]=12;read["paragraph"]=5;read["decoration"]=1;read["size"]=17;Add("学术阅读",read);
 var green=Preset(0xe2f4e9,0x164338,0x21816b,"Microsoft YaHei UI",0);green["check_shape"]=1;green["done_ink"]=0x689389;green["progress_width"]=5;Add("清新薄荷",green);
 var dusk=Preset(0x242335,0xfaf5ff,0xd6b3ff,"Microsoft YaHei UI",0);dusk["bar_bg"]=0x413653;dusk["align"]=1;dusk["highlight"]=0x9561cd;Add("暮紫夜读",dusk);
 var air=Preset(0x142434,0xffffff,0xffdf94,"Microsoft YaHei UI",1);air["opacity"]=0;air["shadow"]=true;air["divider"]=false;air["decoration"]=2;Add("透明文字",air);
 var iris=Preset(0xfffcfa,0x263041,0x6554c0,"Microsoft YaHei UI",0);
 iris["code"]=0x13766a;iris["code_bg"]=0xa1d7ca;iris["highlight"]=0xffce55;
 iris["strong"]=0x263041;iris["paragraph"]=4;iris["heading_size"]=new object[]{22,20,17,16,15,14};
 Add("鸢尾白",iris);
 AddStyles();
 foreach(var f in Directory.GetFiles(root,"*.json").OrderByDescending(x=>File.Exists(x+".star")).ThenBy(x=>x)){
 try{var t=Read(f);Add((File.Exists(f+".star")?"★  ":"")+Path.GetFileNameWithoutExtension(f),t,f);}catch(Exception){status.Text="有主题文件无法读取";}
 }
 index=Math.Max(0,paths.FindIndex(x=>x==select));source.Items.Clear();source.Items.AddRange(labels.ToArray());source.SelectedIndex=index;busy=false;if(page==0&&caption!=null)Rebuild();
 }
 Map Read(string f){
 if(new FileInfo(f).Length>65536)throw new Exception("主题文件过大。");
 return ParseTheme(File.ReadAllText(f));
 }
 Map ParseTheme(string text){
 var t=json.Deserialize<Map>(text);if(t==null||!t.ContainsKey("kind")||!t.ContainsKey("ink"))throw new Exception("请选择轻笺导出的主题。");
 var m=Clone(defaults);
 foreach(var k in defaults.Keys){
 if(!t.ContainsKey(k))continue;
 var a=t[k];var b=defaults[k];if(a==null||a.GetType()!=b.GetType())throw new Exception("配置项类型不匹配 "+k);
 if(b is System.Collections.IList){var ar=(System.Collections.IList)a;var sample=((System.Collections.IList)b)[0];if(ar.Count!=6||ar.Cast<object>().Any(x=>x==null||x.GetType()!=sample.GetType()||x is int&&((int)x<0||(int)x>Auto)))throw new Exception("标题层级设置无效。");}
 if(a is int&&((int)a<0||(int)a>Auto))throw new Exception("数值超出范围。");
 if((k=="density"&&(int)a>2)||(k=="layout"&&(int)a>4)||(k=="shape"&&(int)a>3)||(k=="fastener"&&(int)a>2)||(k=="sticker"&&(int)a>3))throw new Exception("未知样式");
 if(k=="kind"&&(int)a>7)throw new Exception("未知背景类型。");m[k]=a;
 }
 return m;
 }
 void Mix(int n,Map src){
 if(n==10){ApplySet(src);return;}
 if(n<0||n>=Keys.Length||n==8)return;
 var copy=Clone(src);if(n==0)current=copy;else foreach(var k in Keys[n].Split(' '))current[k]=copy[k];
 Rebuild();Changed();
 }
 string Ask(string name){
 string result=null;
 using(var d=EntryDialog("主题名称","主题名称",name,"最多 48 个字符，保存在本机主题库。",48,text=>{
 string s=text.TrimEnd('.');
 if(String.IsNullOrWhiteSpace(s)||s.IndexOfAny(Path.GetInvalidFileNameChars())>=0)return "请输入有效的主题名称。";
 return File.Exists(Path.Combine(root,s+".json"))?"名称已存在，请换一个名称。":null;
 },text=>result=Path.Combine(root,text.TrimEnd('.')+".json"))){
 return d.ShowDialog(this)==DialogResult.OK?result:null;
 }}
 void Write(string file,Map data,bool replace=false){
 AtomicFile.Save(file,Encoding.UTF8.GetBytes(json.Serialize(data)),replace);
 }
 void SaveAs(){string f=Ask("我的搭配");if(f!=null){Write(f,current);Library(f);if(page==0||page==8||page==MixerPage||page==AppearancePage)Rebuild();status.Text="主题已保存";}}
 string Local(){var f=paths[index];if(f==null)throw new Exception("请先将预设另存为自己的主题。");return f;}
 void Rename(){var f=Local();var to=Ask(Path.GetFileNameWithoutExtension(f));if(to==null)return;File.Move(f,to);if(File.Exists(f+".star"))File.Move(f+".star",to+".star");Library(to);}
 void Favorite(){var f=Local();var star=f+".star";if(File.Exists(star))File.Delete(star);else File.WriteAllText(star,"");Library(f);}
 // Template bundles include only active user images. Never extract paths supplied by a package.
 static readonly string[] assetKeys={"image","cover","sticker_file"};
 static byte[] Part(ZipArchive z,string name,int limit){
 var part=z.GetEntry(name);
 if(part==null||part.Length>limit)throw new InvalidDataException("模板文件缺失或过大 "+name);
 using(var input=part.Open())using(var buffer=new MemoryStream()){
 var block=new byte[8192];int read;
 while((read=input.Read(block,0,block.Length))>0){
 if(buffer.Length+read>limit)throw new InvalidDataException("素材过大");
 buffer.Write(block,0,read);}
 return buffer.ToArray();}
 }
 static void WritePart(ZipArchive z,string name,byte[] bytes){
 using(var output=z.CreateEntry(name).Open())output.Write(bytes,0,bytes.Length);
 }
 static void CheckPhoto(byte[] bytes){
 if(bytes.Length>16777216)throw new InvalidDataException("单张素材不能超过 16 MB");
 using(var stream=new MemoryStream(bytes))
 using(var im=Image.FromStream(stream,false,true)){
 if((long)im.Width*im.Height>64000000||
 !(im.RawFormat.Equals(ImageFormat.Png)||im.RawFormat.Equals(ImageFormat.Jpeg)||im.RawFormat.Equals(ImageFormat.Bmp)))
 throw new InvalidDataException("请选择 PNG、JPG 或 BMP 图片。");
 }}
 static bool ActiveAsset(Map data,string key){
 return key=="image"?(int)data["kind"]==4:key=="cover"?((int)data["layout"]==2||(int)data["layout"]==3):(int)data["sticker"]==3;
 }
 void Bundle(string file,int group=0){
 var copy=Clone(current);
 var manifest=new Map{{"format",group==0?"leafstyle":"leafpart"},{"version",1}};
 if(group!=0){
 manifest["component"]=PartNames[Array.IndexOf(MixGroups,group)];
 copy=ComponentKeys(group).ToDictionary(key=>key,key=>copy[key]);
 }
 using(var buffer=new MemoryStream()){
 using(var zip=new ZipArchive(buffer,ZipArchiveMode.Create,true)){
 foreach(var key in assetKeys){
 if(!copy.ContainsKey(key))continue;
 bool active=ActiveAsset(copy,key);
 string path=(string)copy[key];copy[key]="";
 if(group!=0&&active&&key!="cover"&&path=="")throw new InvalidDataException("请先选择组件使用的图片。");
 if(!active||path=="")continue;
 if(new FileInfo(path).Length>16777216)throw new InvalidDataException("单张素材不能超过 16 MB");
 var bytes=File.ReadAllBytes(path);CheckPhoto(bytes);
 string part="assets/"+key;WritePart(zip,part,bytes);copy[key]=part;
 }
 WritePart(zip,"manifest.json",Encoding.UTF8.GetBytes(json.Serialize(manifest)));
 WritePart(zip,"style.json",Encoding.UTF8.GetBytes(json.Serialize(copy)));
 }
 AtomicFile.Save(file,buffer.ToArray(),true);}
 }
 // Runtime limits mirrored from Creator schema. Reject invalid values before
 // binding the partial map to native controls or writing any image files.
 static readonly Dictionary<string,int[]> PartLimits=new Dictionary<string,int[]>{
  {"kind",new[]{0,7}},{"opacity",new[]{0,100}},{"angle",new[]{0,359}},{"fit",new[]{0,3}},
  {"veil",new[]{0,100}},{"radius",new[]{0,40}},{"edge",new[]{0,4}},{"pad",new[]{6,32}},
  {"depth",new[]{0,2}},{"shape",new[]{0,3}},{"layout",new[]{0,4}},{"cover_height",new[]{36,360}},
  {"fastener",new[]{0,2}},{"sticker",new[]{0,3}},{"sticker_size",new[]{16,320}},{"sticker_angle",new[]{0,359}},
  {"sticker_x",new[]{0,100}},{"sticker_y",new[]{0,100}},{"sticker_alpha",new[]{0,100}},{"title_size",new[]{11,24}},
  {"bar",new[]{32,56}},{"decoration",new[]{0,2}},{"align",new[]{0,2}},{"size",new[]{12,36}},
  {"gap",new[]{0,28}},{"paragraph",new[]{0,28}},{"density",new[]{0,2}},{"code_radius",new[]{0,14}},
  {"check_shape",new[]{0,2}},{"progress",new[]{0,2}},{"progress_width",new[]{1,8}},{"tools",new[]{0,2}},
 };
 Map ParsePart(string text,int group){
 var values=json.Deserialize<Map>(text);
 var keys=ComponentKeys(group);
 if(values==null||values.Count!=keys.Length||!keys.All(values.ContainsKey))throw new InvalidDataException("组件字段不完整或包含其他组。");
 var full=Clone(defaults);
 foreach(var pair in values)full[pair.Key]=pair.Value;
 var data=ParseTheme(json.Serialize(full));
 foreach(string key in keys){
 int[] range;
 if(PartLimits.TryGetValue(key,out range)&&((int)data[key]<range[0]||(int)data[key]>range[1]))throw new InvalidDataException("组件数值超出范围 "+key);
 if(key=="heading_size"&&((System.Collections.IList)data[key]).Cast<int>().Any(n=>n>48))throw new InvalidDataException("标题字号超出范围。");
 if(data[key] is string&&!assetKeys.Contains(key)&&(((string)data[key]).Length>31||((string)data[key]).Any(Char.IsControl)))throw new InvalidDataException("字体名称无效。");
 }
 return keys.ToDictionary(key=>key,key=>data[key]);
 }
 Map Unbundle(string file){
 int ignored;return ReadBundle(file,false,out ignored);
 }
 Map ReadBundle(string file,bool partial,out int group){
 group=0;
 if(new FileInfo(file).Length>52*1024*1024)throw new InvalidDataException("模板包过大");
 using(var input=File.OpenRead(file))
 using(var zip=new ZipArchive(input,ZipArchiveMode.Read)){
 var manifest=json.Deserialize<Map>(Encoding.UTF8.GetString(Part(zip,"manifest.json",4096)));
 if(!Equals(manifest["format"],partial?"leafpart":"leafstyle")||!Equals(manifest["version"],1))throw new InvalidDataException("不支持的模板版本");
 if(partial){
 int i=Array.IndexOf(PartNames,manifest["component"] as string);
 if(i<0)throw new InvalidDataException("未知组件类型。");
 group=MixGroups[i];
 if(locked.Contains(group))throw new InvalidDataException(ComponentName(group)+"已锁定，请先解锁。");
 }
 string text=Encoding.UTF8.GetString(Part(zip,"style.json",65536));
 var data=partial?ParsePart(text,group):ParseTheme(text);
 var images=new Dictionary<string,byte[]>();
 foreach(var key in assetKeys){
 if(!data.ContainsKey(key))continue;
 if(partial&&key!="cover"&&ActiveAsset(data,key)&&(string)data[key]=="")throw new InvalidDataException("组件缺少图片。");
 if((string)data[key]=="")continue;
 if(partial&&!ActiveAsset(data,key))throw new InvalidDataException("组件含未启用的图片。");
 string part="assets/"+key;
 if((string)data[key]!=part)throw new InvalidDataException("不支持外部资源引用");
 var bytes=Part(zip,part,16777216);CheckPhoto(bytes);images.Add(key,bytes);
 }
 if(partial){
 var allowed=new HashSet<string>(images.Keys.Select(k=>"assets/"+k)){"manifest.json","style.json"};
 if(zip.Entries.Count!=allowed.Count||zip.Entries.Any(entry=>!allowed.Remove(entry.FullName)))throw new InvalidDataException("组件包含多余或重复文件。");
 }
 if(images.Count>0){
 string dir=Path.Combine(root,"Assets",Guid.NewGuid().ToString("N"));
 Directory.CreateDirectory(dir);
 foreach(var item in images){
 string path=Path.Combine(dir,item.Key+".img");
 File.WriteAllBytes(path,item.Value);data[item.Key]=path;
 }}
 return data;
 }}
 void Import(){
 using(var d=new OpenFileDialog{Filter="轻笺样式和主题|*.leafstyle;*.json"}){
 if(d.ShowDialog(this)!=DialogResult.OK)return;
 var to=Ask(Path.GetFileNameWithoutExtension(d.FileName));if(to==null)return;
 var data=Path.GetExtension(d.FileName).Equals(".leafstyle",StringComparison.OrdinalIgnoreCase)?Unbundle(d.FileName):Read(d.FileName);
 Write(to,data);Library(to);
 }}
 void Export(){
 using(var d=new SaveFileDialog{Filter="轻笺样式包（含自选图片）|*.leafstyle|主题配置（引用本机路径）|*.json",FileName="轻笺搭配"}){
 if(d.ShowDialog(this)!=DialogResult.OK)return;
 string ext=Path.GetExtension(d.FileName).ToLowerInvariant();
 if(ext==".leafstyle")Bundle(d.FileName);
 else if(ext==".json"&&!String.Equals(Path.GetFullPath(d.FileName),Path.GetFullPath(Path.Combine(root,"..","notes.json")),StringComparison.OrdinalIgnoreCase))Write(d.FileName,current,true);
 else throw new Exception("请使用新的 .leafstyle 或 .json 文件名");
 }}

 internal static GraphicsPath DialogRound(RectangleF r,float radius){return Round(r,radius);}
 sealed class ResourceCard{
 public string Name,StarFile;
 public Map Data;
 public int ApplyCommand;
 public bool Favorite{get{return File.Exists(StarFile);}}
 }
 static readonly string[] ResourceLayouts={"普通正文","四方格","康奈尔","看板","周计划"};
 List<ResourceCard> ResourceThemes(){
 var entries=new List<ResourceCard>();
 Action<string,Map,string> add=(name,data,path)=>{
 entries.Add(new ResourceCard{Name=name,Data=data,ApplyCommand=2,
 StarFile=path==null?Path.Combine(root,"favorite-theme-"+name+".star"):path+".star"});
 };
 Func<string,Map> from=name=>themes[labels.IndexOf(name)];
 add("素笺",from("素笺"),null);
 add("薄荷",from("清新薄荷"),null);
 add("夜海",from("夜海"),null);
 var grid=Preset(0xeee8fb,0x302845,0x674ac4,"Microsoft YaHei UI",6);
 add("方格",grid,null);
 add("横线",from("手记"),null);
 var mountain=Preset(0xe2ebf4,0x24354c,0x466890,"Microsoft YaHei UI",4);
 mountain["image"]=Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"assets","sea.jpg");
 add("海岸",mountain,null);
 for(int i=1;i<themes.Count;i++){
 if(paths[i]==null&&entries.Any(c=>ReferenceEquals(c.Data,themes[i])))continue;
 add(paths[i]==null?labels[i]:Path.GetFileNameWithoutExtension(paths[i]),themes[i],paths[i]);
 }
 return entries;
 }
 List<ResourceCard> ResourcePages(){
 var layouts=Fetch(9);
 return ResourceLayouts.Select((name,i)=>new ResourceCard{Name=name,Data=layouts[name] as Map,
 ApplyCommand=20+i,StarFile=Path.Combine(root,"favorite-layout-"+i+".star")}).ToList();
 }
 bool Resources(bool layout,bool standalone){
 using(var dialog=new ResourceCenter(this,layout)){
 return (standalone?dialog.ShowDialog():dialog.ShowDialog(this))==DialogResult.OK;
 }}
 void ApplyResource(ResourceCard card){
 Map before=current;
 if(card.ApplyCommand==2){
 current=UnlockedTheme(card.Data);
 }
 try{
 if(!Push(card.ApplyCommand))throw new Exception("无法应用，请确认便签仍然打开。");
 }catch{current=before;throw;}
 }
 sealed class ResourceThumb:Button{
 readonly ResourceCard card;
 readonly ResourceCenter owner;
 public bool Selected;
 public ResourceCard Resource{get{return card;}}
 public ResourceThumb(ResourceCard card,ResourceCenter owner){
 this.card=card;this.owner=owner;Text=card.Name;AccessibleName=card.Name;
 FlatStyle=FlatStyle.Flat;FlatAppearance.BorderSize=0;Cursor=Cursors.Hand;DoubleBuffered=true;
 }
 protected override void OnGotFocus(EventArgs e){base.OnGotFocus(e);Invalidate();}
 protected override void OnLostFocus(EventArgs e){base.OnLostFocus(e);Invalidate();}
 protected override void OnPaint(PaintEventArgs e){
 var g=e.Graphics;g.Clear(Parent.BackColor);g.SmoothingMode=SmoothingMode.AntiAlias;
 float u=owner.Unit;
 var r=new RectangleF(2*u,2*u,Width-4*u,Height-5*u);
 using(var outline=Round(r,8*u)){
 var clip=g.Save();g.SetClip(outline);
 if(card.ApplyCommand==2)PaintTheme(g,r,u);else PaintLayout(g,r,u);
 g.Restore(clip);
 using(var pen=new Pen(Selected||Focused?owner.Purple:owner.Line,(Selected?2:1)*u))g.DrawPath(pen,outline);
 }
 if(!Selected)return;
 var check=new Rectangle(Width-owner.Px(32),owner.Px(9),owner.Px(22),owner.Px(22));
 using(var brush=new SolidBrush(DialogColors.Accent))g.FillEllipse(brush,check);
 DialogText.Draw(g,"✓",Font,check,Color.White,TextFormatFlags.HorizontalCenter|TextFormatFlags.VerticalCenter|TextFormatFlags.NoPadding);
 }
 void PaintTheme(Graphics g,RectangleF r,float u){
 var t=card.Data;int kind=(int)t["kind"];
 var bg=Hex((int)t["bg"]);var ink=Hex((int)t["ink"]);
 using(Brush fill=kind==3? (Brush)new LinearGradientBrush(r,bg,Hex((int)t["end"]),(int)t["angle"]):new SolidBrush(bg))
 g.FillRectangle(fill,r);
 string path=kind==4?(string)t["image"]:(int)t["layout"]==2||(int)t["layout"]==3?
 Path.Combine(AppDomain.CurrentDomain.BaseDirectory,"assets","photo.jpg"):"";
 if(path!=""&&File.Exists(path))try{
 using(var image=Image.FromFile(path)){
 var area=r;if(kind!=4)area.Height*=.47f;
 float k=Math.Max(area.Width/image.Width,area.Height/image.Height);
 var state=g.Save();g.SetClip(area,CombineMode.Intersect);
 g.DrawImage(image,area.X+(area.Width-image.Width*k)/2,area.Y+(area.Height-image.Height*k)/2,image.Width*k,image.Height*k);
 g.Restore(state);
 }
 }catch(ArgumentException){}catch(IOException){}catch(UnauthorizedAccessException){}
 if(kind==5||kind==6)using(var pen=new Pen(Blend(bg,ink,35),u)){
 for(float y=r.Top+14*u;y<r.Bottom;y+=14*u)g.DrawLine(pen,r.Left,y,r.Right,y);
 if(kind==6)for(float x=r.Left+14*u;x<r.Right;x+=14*u)g.DrawLine(pen,x,r.Top,x,r.Bottom);
 }
 var family=(string)t["face"];var title=(string)t["title_face"];
 float start=r.Left+15*u,top=r.Top+(path!=""&&kind!=4?85:27)*u;
 if(kind==4)using(var veil=new SolidBrush(Color.FromArgb(172,bg)))g.FillRectangle(veil,r);
 using(var header=new Font(String.IsNullOrEmpty(title)?family:title,16*u,FontStyle.Bold,GraphicsUnit.Pixel))
 using(var body=new Font(family,13*u,(bool)t["bold"]?FontStyle.Bold:FontStyle.Regular,GraphicsUnit.Pixel))
 {
 var area=new Rectangle((int)start,(int)top,(int)(r.Right-start-9*u),(int)(23*u));
 const TextFormatFlags flags=TextFormatFlags.VerticalCenter|TextFormatFlags.SingleLine|TextFormatFlags.EndEllipsis;
 DialogText.Draw(g,"周末计划",header,area,ink,flags);
 area.Y+=(int)(28*u);
 DialogText.Draw(g,"去公园散步",body,area,ink,flags);
 area.Y+=(int)(24*u);
 if(area.Bottom<r.Bottom)DialogText.Draw(g,"读完手边的书",body,area,ink,flags);
 }
 }
 void PaintLayout(Graphics g,RectangleF r,float u){
 using(var fill=new SolidBrush(owner.PreviewFill))g.FillRectangle(fill,r);
 r.Inflate(-r.Width*.13f,-r.Height*.13f);
 object root;
 DrawNode(g,r,card.Data!=null&&card.Data.TryGetValue("root",out root)?root as Map:null,u);
 }
 void DrawNode(Graphics g,RectangleF r,Map node,float u){
 object value;
 if(node!=null&&node.TryGetValue("type",out value)&&Equals(value,"split")){
 var a=r;var b=r;float ratio=Convert.ToSingle(node["ratio"])/100;
 if(Equals(node["axis"],"x")){
 a.Width=r.Width*ratio-2*u;b.X=a.Right+4*u;b.Width=r.Right-b.X;
 }else{
 a.Height=r.Height*ratio-2*u;b.Y=a.Bottom+4*u;b.Height=r.Bottom-b.Y;
 }
 DrawNode(g,a,node["first"] as Map,u);DrawNode(g,b,node["second"] as Map,u);return;
 }
 if(r.Width<8*u||r.Height<8*u)return;
 using(var outline=Round(r,3*u))
 using(var brush=new SolidBrush(owner.CellFill))
 using(var pen=new Pen(owner.Line,u)){
 g.FillPath(brush,outline);g.DrawPath(pen,outline);
 }
 using(var heading=new SolidBrush(owner.Purple))
 using(var line=new SolidBrush(Blend(owner.CellFill,owner.Purple,65))){
 g.FillRectangle(heading,r.X+5*u,r.Y+5*u,Math.Min(r.Width*.42f,r.Width-7*u),2*u);
 for(float y=r.Y+11*u;y<r.Bottom-3*u;y+=6*u)g.FillRectangle(line,r.X+5*u,y,Math.Max(1,r.Width-10*u),u);
 }
 }
 }
 sealed class ResourceCenter:FramedDialog{
 public readonly Studio Studio;
 public readonly Color Purple,Line,PreviewFill,CellFill;
 readonly Color canvas,ink,muted;
 readonly Panel grid;
 readonly Button theme,layout,all,stars,confirm;
 readonly Label status;
 readonly List<ResourceCard> themes;
 List<ResourceCard> layouts;
 bool showLayouts,onlyStars;
 ResourceCard selectedTheme,selectedLayout;
 ResourceCard Selected{get{return showLayouts?selectedLayout:selectedTheme;}}
 public ResourceCenter(Studio studio,bool startLayouts){
 Studio=studio;
 var palette=studio.night?DialogColors.Dark:DialogColors.Light;
 Purple=palette.Link;Line=palette.Line;PreviewFill=palette.Tint;CellFill=palette.Surface;
 canvas=palette.Paper;ink=palette.Ink;muted=palette.Muted;
 var area=Screen.FromHandle(studio.Visible?studio.Handle:studio.note).WorkingArea;
 Unit=MonitorLayout.Fit(area,MonitorLayout.Dpi(studio.Visible?studio.Handle:studio.note,area),696,645);
 Font=new Font("Microsoft YaHei UI",10*Unit/MonitorLayout.SystemScale);BackColor=canvas;ForeColor=ink;Text="资源中心";StartPosition=FormStartPosition.CenterScreen;
 AutoScaleMode=AutoScaleMode.None;FormBorderStyle=FormBorderStyle.None;
 MaximizeBox=false;MinimizeBox=false;ShowInTaskbar=!studio.Visible;
 ClientSize=new Size(Px(690),Px(617));
 var tabs=AddAt(this,new Panel{BackColor=canvas},0,0,690,48);
 theme=ButtonAt(tabs,"◈  主题",18,5,94,37,()=>ChangeTab(false));
 layout=ButtonAt(tabs,"▦  版式",122,5,94,37,()=>ChangeTab(true));
 AddAt(this,new Panel{BackColor=Line},0,47,690,1);
 all=ButtonAt(this,"全部",22,62,76,30,()=>Filter(false));
 stars=ButtonAt(this,"收藏",101,62,76,30,()=>Filter(true));
 grid=AddAt(this,new Sheet{BackColor=canvas,AutoScroll=true,TabStop=false},22,106,662,452);
 AddAt(this,new Panel{BackColor=Line},0,563,690,1);
 var cancel=ButtonAt(this,"取消",22,573,88,33,()=>DialogResult=DialogResult.Cancel);
 cancel.DialogResult=DialogResult.Cancel;CancelButton=cancel;
 status=AddAt(this,new DialogLabel{TextAlign=ContentAlignment.MiddleLeft,AutoEllipsis=true},124,573,355,33);status.ForeColor=muted;
 confirm=ButtonAt(this,"应用到此便签",506,573,162,33,Confirm);
 confirm.BackColor=DialogColors.Accent;((DialogButton)confirm).Edge=DialogColors.Accent;confirm.ForeColor=Color.White;
 InstallCaption(Px(28),Math.Max(1,Px(5)/2),Line,DialogColors.Accent);
 themes=studio.ResourceThemes();
 selectedTheme=themes.FirstOrDefault(c=>studio.json.Serialize(c.Data)==studio.json.Serialize(studio.current));
 ChangeTab(startLayouts);
 TrackLayout(area,Unit,grid);
 }
 protected override void OnScaleChanged(float ratio){
 Unit=BaseUnit*ratio;
 RebuildGrid(true);
 }
 public float Unit;
 public int Px(int n){return (int)Math.Round(n*Unit);}
 T AddAt<T>(Control parent,T c,int x,int y,int w,int h)where T:Control{
 c.SetBounds(Px(x),Px(y),Px(w),Px(h));parent.Controls.Add(c);return c;
 }
 Button ButtonAt(Control parent,string name,int x,int y,int w,int h,Action action){
 var button=AddAt(parent,new DialogButton{Edge=Line,Highlight=Purple,Text=name,TextAlign=ContentAlignment.MiddleCenter,
 BackColor=canvas,ForeColor=ink,Outline=true,Cursor=Cursors.Hand},x,y,w,h);
 button.Click+=(s,e)=>action();return button;
 }
 void ChangeTab(bool value){
 showLayouts=value;status.Text="";
 if(value&&layouts==null){
 try{
 layouts=Studio.ResourcePages();
 int active=Studio.Rpc(8)-1;
 if(active>=0&&active<layouts.Count)selectedLayout=layouts[active];
 }catch(Exception){status.Text="无法读取这张便签的版式。";}
 }
 RebuildGrid(false);
 }
 void Filter(bool value){onlyStars=value;RebuildGrid(false);}
 void StyleButton(Button b,bool selected){
 bool primary=b==theme||b==layout;
 b.BackColor=selected?(primary?DialogColors.Accent:PreviewFill):canvas;
 b.ForeColor=selected?(primary?Color.White:Purple):ink;
 ((DialogButton)b).Edge=selected?(primary?DialogColors.Accent:Purple):Line;
 b.Invalidate();
 }
 void RebuildGrid(bool retainScroll){
 int position=retainScroll?-grid.AutoScrollPosition.Y:0;
 grid.SuspendLayout();
 grid.AutoScrollPosition=Point.Empty;
 while(grid.Controls.Count>0)grid.Controls[0].Dispose();
 var source=showLayouts?layouts:themes;
 var cards=source==null?new ResourceCard[0]:source.Where(c=>!onlyStars||c.Favorite).ToArray();
 for(int i=0;i<cards.Length;i++){
 var card=cards[i];int x=i%3*220,y=i/3*226;
 var thumb=AddAt(grid,new ResourceThumb(card,this){Selected=card==Selected},x,y,204,170);
 thumb.Click+=(s,e)=>SelectCard(card);
 bool favorite=card.Favorite;
 var star=ButtonAt(grid,favorite?"★":"☆",x,y+171,34,34,()=>ToggleStar(card));
 star.ForeColor=favorite?Hex(Studio.night?0xffca69:0xa65c04):muted;((DialogButton)star).Outline=false;star.AccessibleName=(favorite?"取消收藏 ":"收藏 ")+card.Name;
 var name=ButtonAt(grid,card.Name,x+35,y+171,169,34,()=>SelectCard(card));
 name.TextAlign=ContentAlignment.MiddleLeft;((DialogButton)name).Outline=false;
 }
 if(cards.Length==0){
 var empty=AddAt(grid,new DialogLabel{Text=onlyStars?"还没有收藏。点资源名称左侧的星标即可收藏。":"暂无可用版式"},0,16,620,36);
 empty.ForeColor=muted;empty.TextAlign=ContentAlignment.MiddleCenter;
 }
 StyleButton(theme,!showLayouts);StyleButton(layout,showLayouts);StyleButton(all,!onlyStars);StyleButton(stars,onlyStars);
 SelectionStatus(Selected!=null&&cards.Contains(Selected));
 grid.ResumeLayout(true);
 grid.AutoScrollPosition=new Point(0,position);
 }
 void SelectCard(ResourceCard card){
 if(showLayouts)selectedLayout=card;else selectedTheme=card;
 foreach(var thumb in grid.Controls.OfType<ResourceThumb>()){
 thumb.Selected=ReferenceEquals(thumb.Resource,card);
 thumb.Invalidate();
 }
 SelectionStatus(true);
 }
 void SelectionStatus(bool enabled){
 confirm.Enabled=enabled;
 if(showLayouts&&layouts==null)return;
 status.Text=enabled?"已选 · "+Selected.Name:onlyStars?"从收藏中选择"+(showLayouts?"版式":"主题"):"选择"+(showLayouts?"版式":"主题")+"后应用到当前便签";
 }
 void ToggleStar(ResourceCard card){
 try{
 if(card.Favorite)File.Delete(card.StarFile);
 else using(File.Open(card.StarFile,FileMode.OpenOrCreate,FileAccess.Write,FileShare.ReadWrite)){}
 status.Text="";RebuildGrid(true);
 }catch(Exception){status.Text="无法保存收藏，请检查主题目录。";}
 }
 void Confirm(){
 if(Selected==null)return;
 try{Studio.ApplyResource(Selected);DialogResult=DialogResult.OK;}
 catch(Exception ex){status.Text=ex.Message;}
 }
 }

 void ApplyNow(){if(!stale){Close();return;}if(!Push(2))throw new Exception("无法应用，请确认便签仍然打开。");Close();}
 Studio(IntPtr hwnd,bool resources=false){
 note=hwnd;
 sharedSection=MemoryMappedFile.CreateNew(@"Local\LeafStudio-"+pid,8<<20);view=sharedSection.CreateViewAccessor();
 defaults=Fetch(1);original=Fetch(0);current=Clone(original);Directory.CreateDirectory(root);
 var work=Screen.FromHandle(note).WorkingArea;
 scale=MonitorLayout.Fit(work,MonitorLayout.Dpi(note,work),1024,666+HeaderHeight);
 fontScale=scale/MonitorLayout.SystemScale;
 AutoScaleMode=AutoScaleMode.None;Font=new Font("Microsoft YaHei UI",10*fontScale);
 int length=Rpc(7);byte[] title=new byte[Math.Max(0,Math.Min(512,length))];view.ReadArray(0,title,0,title.Length);
 noteTitle=Encoding.UTF8.GetString(title);Text="设置中心  ·  "+noteTitle+"  —  轻笺";
 DoubleBuffered=true;FormBorderStyle=FormBorderStyle.None;ClientSize=new Size(D(1024),D(666)+D(HeaderHeight));MaximizeBox=false;StartPosition=FormStartPosition.CenterScreen;
 MonitorLayout.Center(this,work);
 snapshot=json.Serialize(original);Colors();Build();HandleCreated+=(a,b)=>ThemeFrame();ThemeFrame();
 timer.Tick+=(a,b)=>RefreshNote();Library();if(!resources)SelectTab(AppearancePage);
 Disposed+=(a,b)=>{if(picture.Image!=null)picture.Image.Dispose();timer.Dispose();tip.Dispose();view.Dispose();sharedSection.Dispose();};
 }
 static string DataRoot(){return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"LeafNote2");}
 [STAThread]static void Main(string[] args){
 if(!MonitorLayout.Enable())SetProcessDPIAware();Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
 if(args.Length==1 && args[0]=="--settings"){
 try{Application.Run(new GlobalSettings(DataRoot()));}
 catch(Exception e){MessageBox.Show(e.Message,"轻笺 · 全局设置");}
 return;
 }
 try{bool resources=args.Length==2&&(args[1]=="--resources"||args[1]=="--layouts");
 if(args.Length!=1&&!resources){MessageBox.Show("右键单张便签，选择「设置中心」，或按 Ctrl+E。","轻笺");return;}
 using(var studio=new Studio(new IntPtr(long.Parse(args[0])),resources)){
 if(resources)studio.Resources(args[1]=="--layouts",true);
 else Application.Run(studio);}}
 catch(Exception ex){MessageBox.Show(ex.Message,"轻笺 · 设置中心");}
 }
}
