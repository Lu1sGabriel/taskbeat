Add-Type -TypeDefinition @'
using System;using System.Runtime.InteropServices;
[Guid("5CDF2C82-841E-4546-9722-0CF74078229A"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IAEV{int a();int b();int c();int d();int e();int f();int GetMasterVolumeLevelScalar(out float v);int h();int i();int j();int k();int l();int GetMute(out bool m);}
[Guid("D666063F-1587-4E43-81F1-B948E807363F"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMD{int Activate(ref Guid id,int ctx,IntPtr p,[MarshalAs(UnmanagedType.IUnknown)]out object o);}
[Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"),InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IMMDE{int x();int GetDefaultAudioEndpoint(int f,int r,out IMMD d);}
[ComImport,Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]public class E{}
public class V{public static string G(){IMMD d;((IMMDE)new E()).GetDefaultAudioEndpoint(0,1,out d);var g=typeof(IAEV).GUID;object o;d.Activate(ref g,23,IntPtr.Zero,out o);float v;bool m;var a=(IAEV)o;a.GetMasterVolumeLevelScalar(out v);a.GetMute(out m);return "volume "+v+" mudo "+m;}}
'@
[V]::G()
