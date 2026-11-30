# Cópia de investigação (nunca vai para o git): sem ícone na bandeja, sem widget à vista,
# sem dono na barra de tarefas, RESCAN e trim por variável, e sondas de vazamento nos testes.
import sys
root = sys.argv[1]


def ed(p, a, b):
    p = root + '/' + p
    t = open(p, encoding='utf-8', newline='').read()
    nl = '\r\n' if '\r\n' in t else '\n'
    t = t.replace('\r\n', '\n')
    assert t.count(a) == 1, (p, a, t.count(a))
    open(p, 'w', encoding='utf-8', newline='').write(t.replace(a, b).replace('\n', nl))


def app(p, b):
    with open(root + '/' + p, 'a', encoding='utf-8', newline='') as f:
        f.write(b)


ed('src/tray.rs', '        let _ = Shell_NotifyIconW(NIM_ADD, &nid);', '        let _ = &nid;')
ed('src/overlay/frame_loop.rs', '                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);', '')
ed('src/overlay/window.rs', '                SetWindowLongPtrW(self.hwnd, GWLP_HWNDPARENT, tb.0 as isize);', '                let _ = tb;')
ed('src/launchers.rs', 'const RESCAN: Duration = Duration::from_secs(30 * 60);', '''fn rescan() -> Duration {
    Duration::from_secs(std::env::var("INV_RESCAN").ok().and_then(|s| s.parse().ok()).unwrap_or(1800))
}''')
ed('src/launchers.rs', 't.elapsed() < RESCAN', 't.elapsed() < rescan()')

PROBE = r'''

#[cfg(test)]
pub mod memprobe {
    #[repr(C)]
    #[derive(Default)]
    struct Ex { cb: u32, pf: u32, v: [usize; 9] }
    windows_core::link!("kernel32.dll" "system" fn K32GetProcessMemoryInfo(h: isize, m: *mut Ex, cb: u32) -> i32);
    /// (working set, privada) em KB.
    pub fn mem() -> (f64, f64) {
        let mut m = Ex { cb: size_of::<Ex>() as u32, ..Default::default() };
        // SAFETY: `m` local com o tamanho dito; -1 é este processo.
        unsafe { K32GetProcessMemoryInfo(-1, &mut m, size_of::<Ex>() as u32) };
        (m.v[1] as f64 / 1024.0, m.v[8] as f64 / 1024.0)
    }
    /// Roda `f` em blocos e mostra a privada por iteração em cada bloco (o primeiro aquece).
    pub fn run(name: &str, n: usize, mut f: impl FnMut()) {
        let mut last = mem();
        for b in 0..6 {
            for _ in 0..n { f(); }
            let m = mem();
            println!("SONDA {name} bloco {b} ({n}x): ws {:+.0} KB, privada {:+.0} KB, {:+.3} KB/vez", m.0 - last.0, m.1 - last.1, (m.1 - last.1) / n as f64);
            last = m;
        }
    }
}
'''
app('src/stats.rs', PROBE)
ed('src/main.rs', '#[cfg(windows)]\nfn main() {', '#[cfg(test)]\nuse stats::memprobe;\n#[cfg(windows)]\nfn main() {')
app('src/vsync.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_vsync() {
        crate::memprobe::run("dxgi Found::find", 100, || drop(super::Found::find(0)));
        crate::memprobe::run("Pacer", 20, || drop(super::Pacer::new(super::Target::Event)));
    }
}
''')
app('src/volume.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_volume() {
        // SAFETY: antes dos objetos, na thread do teste.
        let _c = unsafe { crate::win::guard::ComInit::new(windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let mut v = super::Volume::new();
        crate::memprobe::run("volume (reabre a saida)", 100, || { super::output_changed(); let _ = v.endpoint(); });
    }
}
''')
app('src/system.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_cores() {
        // SAFETY: antes dos objetos, na thread do teste.
        let _c = unsafe { crate::win::guard::ComInit::new(windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let p = crate::config::Config::default().palette;
        crate::memprobe::run("system::colors", 200, || { let _ = super::colors(p); });
    }
}
''')
app('src/text.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_texto() {
        crate::memprobe::run("TextRenderer novo + escala", 20, || { let mut t = super::TextRenderer::new(); t.set_scale(1.25); });
        let mut t = super::TextRenderer::new();
        let mut k = 1.0;
        crate::memprobe::run("TextRenderer set_scale alternado", 20, || { k = if k == 1.0 { 1.5 } else { 1.0 }; t.set_scale(k); });
    }
}
''')
app('src/overlay/acrylic.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_superficie() {
        let mut s = None;
        let mut w = 400;
        crate::memprobe::run("Surface::ensure recriada", 200, || { w = if w == 400 { 500 } else { 400 }; super::Surface::ensure(&mut s, w, 60); });
    }
}
''')
app('src/taskbar.rs', r'''
#[cfg(test)]
mod inv {
    use super::*;
    #[test]
    #[ignore]
    fn sonda_barra() {
        // SAFETY: antes dos objetos, na thread do teste.
        let _c = unsafe { crate::win::guard::ComInit::new(COINIT_MULTITHREADED) };
        // SAFETY: COM iniciado acima.
        let uia = unsafe { CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER) }.unwrap();
        let id = VARIANT::from("WidgetsButton");
        crate::memprobe::run("UIA find_on_taskbar", 10, || drop(find_on_taskbar(&uia, &id)));
        let cfg = Config::default();
        crate::memprobe::run("taskbar::compute", 500, || { let _ = compute(&cfg, 200); });
    }
}
''')
app('src/launchers.rs', r'''
#[cfg(test)]
mod inv {
    #[test]
    #[ignore]
    fn sonda_scan() {
        // SAFETY: antes dos objetos, na thread do teste.
        let _c = unsafe { crate::win::guard::ComInit::new(super::COINIT_APARTMENTTHREADED) };
        crate::memprobe::run("launchers::scan", 4, || drop(super::scan()));
        crate::system::trim_memory();
        let a = crate::memprobe::mem();
        drop(super::scan());
        let b = crate::memprobe::mem();
        println!("SONDA scan depois do trim: ws {:.0} -> {:.0} KB, privada {:+.0} KB", a.0, b.0, b.1 - a.1);
    }
}
''')
print('ok')
