// Inserted in the Studio constructor of an isolated smoke build.
 Shown+=(z,q)=>BeginInvoke(new Action(()=>{
 try{
 foreach(int k in new int[]{11,1,3,10,12,13,14,8,0,2,4,6,7,9}){
 SelectTab(k);RefreshNote();
 if(Environment.GetEnvironmentVariable("LEAF_SHOWCASE")=="1"){
    PerformLayout();Refresh();
    using(var frame=new Bitmap(Width,Height)){
       DrawToBitmap(frame,new Rectangle(0,0,Width,Height));
       frame.Save(Path.Combine(DataRoot(),"studio"+k+".png"),System.Drawing.Imaging.ImageFormat.Png);
    }
 }
 if(picture.Image==null)throw new Exception(status.Text);
 }
 SelectTab(AppearancePage);
 if(source.Visible||use.Visible||!reset.Visible||nav.Count(c=>c.Visible)!=14)throw new Exception("overview navigation");
 var startStyle=json.Serialize(current);
 int nextDepth=(I("depth")+1)%3;
 ((Tile)fields.Controls["depth"+nextDepth]).PerformClick();
 if(I("depth")!=nextDepth||!stale)throw new Exception("shadow control");
 Travel(false);
 if(json.Serialize(current)!=startStyle)throw new Exception("shadow undo");
 var radius=(NumericUpDown)fields.Controls.Find("radiusValue",true).Single();
 radius.Value=I("radius")==40?1:40;
 if(I("radius")!=radius.Value||!stale)throw new Exception("radius control");
 Travel(false);
 var track=fields.Controls["radiusTrack"];
 int historyBefore=past.Count;
 int sliderY=track.Height/2;
 foreach(int msg in new[]{513,512,512,514}){
 int x=msg==513?D(18):msg==514?track.Width-D(14):track.Width/2;
 SendMessage(track.Handle,msg,(IntPtr)(msg==514?0:1),(IntPtr)(x+sliderY*65536));
 }
 if(past.Count!=historyBefore+1||I("radius")<36)throw new Exception("slider drag history");
 Travel(false);
 if(json.Serialize(current)!=startStyle)throw new Exception("slider drag undo");
 var color=fields.Controls.OfType<Tile>().First(c=>c.Dot&&!c.Selected);
 color.PerformClick();
 if(I("kind")!=0||I("bg")!=color.Swatch)throw new Exception("paper control");
 Travel(false);
 if(json.Serialize(current)!=startStyle||stale)throw new Exception("paper undo");
 // QA redirects the export picker to the isolated notes directory.
 NativeAction(45);
 string exported=Path.Combine(DataRoot(),"notes.leafnotes");
 File.Move(exported,Path.Combine(DataRoot(),"center-export.leafnotes"));
 // Exercise the same refit used by WM_DPICHANGED without altering desktop DPI.
 SelectTab(AppearancePage);
 var originalScale=scale;
 var previous=json.Serialize(current);
 var large=new Rectangle(-4000,20,3840,2160);
 Put("radius",17);
 var pendingStyle=json.Serialize(current);
 var defaultPath=Path.Combine(DataRoot(),"default.json");
 Write(defaultPath,original);
 var originalBytes=File.ReadAllBytes(defaultPath);
 using(var hold=new FileStream(defaultPath,FileMode.Open,FileAccess.Read,FileShare.Read)){
 bool blocked=false;
 try{Write(defaultPath,current,true);}catch(IOException){blocked=true;}
 if(!blocked||!originalBytes.SequenceEqual(File.ReadAllBytes(defaultPath)))throw new Exception("atomic replace");
 }
 Write(defaultPath,current,true);
 if(File.ReadAllText(defaultPath)!=pendingStyle||Directory.GetFiles(DataRoot(),"*.tmp").Length!=0)throw new Exception("atomic retry");
 File.Delete(defaultPath);
 using(var resource=new ResourceCenter(this,false))
 using(var preferences=new GlobalSettings(DataRoot())){
 var sizes=preferences.Controls.OfType<NumericUpDown>().ToArray();
 sizes[0].Value=421;
 foreach(int dpi in new int[]{96,120,144,168,192,96,120}){
 FitMonitor(large,dpi);
 resource.FitMonitor(large,dpi);
 preferences.FitMonitor(large,dpi);
 if(Width!=1024*dpi/96||Height!=D(666)+D(HeaderHeight)||Math.Abs(resource.Width-695*dpi/96)>5||
 Math.Abs(preferences.Width-498*dpi/120)>4||sizes[0].Value!=421||
 page!=AppearancePage||json.Serialize(current)!=pendingStyle||!stale)throw new Exception("DPI state "+dpi);
 }
 var small=new Rectangle(-1280,0,1280,696);
 FitMonitor(small,192);
 if(Height>small.Height||Width>small.Width)throw new Exception("work area");
 }
 FitMonitor(large,(int)Math.Round(96*originalScale));
 Travel(false);
 if(previous!=json.Serialize(current))throw new Exception("DPI undo");
 if(originalScale>=1.24f&&zoom!=100)throw new Exception("preview zoom not restored");
 ChangeLook();
 if(Environment.GetEnvironmentVariable("LEAF_SHOWCASE")=="1"){
 foreach(int k in new[]{11,10,3,12}) {
 SelectTab(k);RefreshNote();PerformLayout();Refresh();
 using(var image=new Bitmap(Width,Height)){
 DrawToBitmap(image,new Rectangle(0,0,Width,Height));
 image.Save(Path.Combine(DataRoot(),"studio-dark"+k+".png"),System.Drawing.Imaging.ImageFormat.Png);}
 }}
 SelectTab(10);
 var savedPart=Path.Combine(DataRoot(),"qa.leafpart");
 var baseline=Clone(current);
 foreach(int group in MixGroups){
 Bundle(savedPart,group);
 int observed;
 var data=ReadBundle(savedPart,true,out observed);
 if(observed!=group||data.Count!=ComponentKeys(group).Length||!ComponentKeys(group).All(k=>json.Serialize(data[k])==json.Serialize(baseline[k])))throw new Exception("component roundtrip "+group);
 }
 current["radius"]=19;
 Bundle(savedPart,FrameGroup);
 current=Clone(baseline);
 locked.Add(FrameGroup);
 bool denied=false;
 try{PreviewPart(savedPart);}catch(InvalidDataException){denied=true;}
 locked.Remove(FrameGroup);
 if(!denied||stale)throw new Exception("locked import");
 PreviewPart(savedPart);
 if(I("radius")!=19||!stale||I("bg")!=(int)baseline["bg"])throw new Exception("component preview");
 Travel(false);
 if(stale)throw new Exception("component undo");
 Travel(true);
 if(I("radius")!=19)throw new Exception("component redo");
 Travel(false);
 var frameChoice=fields.Controls.OfType<SelectButton>().First(b=>Equals(b.Tag,FrameGroup));
 if(!frameChoice.Items.Contains("导入 · qa"))throw new Exception("missing part source");
 frameChoice.SelectedIndex=frameChoice.Items.IndexOf("导入 · qa");
 if(I("radius")!=19)throw new Exception("reselect part");
 Travel(false);
 File.Delete(savedPart);
 var first=fields.Controls.OfType<SelectButton>().First(b=>Equals(b.Tag,1));
 first.SelectedIndex=4;
 if(I("bg")!=(int)themes[4]["bg"]) throw new Exception("borrow");
 fields.Controls.OfType<Tile>().First(b=>b.AccessibleName=="锁定背景").PerformClick();
 ApplySet(themes[2]);
 if(I("bg")!=(int)themes[4]["bg"])throw new Exception("lock");
 Travel(false);Travel(false);
 if(stale)throw new Exception("undo");
 Travel(true);
 if(!stale)throw new Exception("redo");
 Travel(false);

 SelectTab(11);
 Put("opacity",63);
 if(!fields.Controls.OfType<SelectButton>().Any(b=>Equals(b.Tag,1)&&b.Text=="自定义"))throw new Exception("manual change");
 Travel(false);
 File.WriteAllText(Path.Combine(DataRoot(),"center-ok"),"PASS");
 }catch(Exception ex){File.WriteAllText(Path.Combine(DataRoot(),"center-error"),ex.ToString());}
 Close();
 }));
