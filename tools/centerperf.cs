// Test helper only. Let the controller record this child before it exits.
 Shown+=(o,args)=>BeginInvoke(new Action(()=>{
 try{
 RefreshNote();
 if(picture.Image==null)throw new Exception(status.Text);
 SelectTab(10);SelectTab(11);RefreshNote();
 using(var proc=Process.GetCurrentProcess()){
 File.WriteAllText(Path.Combine(DataRoot(),"child-"+pid),proc.PrivateMemorySize64.ToString());
 }
 }catch(Exception ex){File.WriteAllText(Path.Combine(DataRoot(),"center-error"),ex.ToString());}
 Close();
 }));
