//! Peças do Win32 usadas por vários módulos.

pub mod guard;
pub mod wait;

/// O `MAKEINTRESOURCE(id)` do Win32: o número vai no lugar do ponteiro, sem
/// apontar para nada. Nada de `ptr::dangling()` aqui: ele devolve o
/// **alinhamento** do tipo (2 para `u16`), que seria o recurso 2.
pub const fn resource_id(id: u16) -> windows::core::PCWSTR {
    windows::core::PCWSTR(std::ptr::without_provenance(id as usize))
}

#[cfg(test)]
mod tests {
    #[test]
    fn resource_id_e_o_numero_do_recurso() {
        assert_eq!(super::resource_id(1).0.addr(), 1);
        assert_eq!(super::resource_id(u16::MAX).0.addr(), 0xFFFF);
    }
}
