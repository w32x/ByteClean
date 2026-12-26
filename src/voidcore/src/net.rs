// idioma: Rust 2021, arquivo: net.rs, runtime: Windows 11, alvo: voidcore
//! Limpeza de rede: cache DNS, tabela ARP, concessão DHCP, Winsock/TCP-IP e perfis Wi-Fi.
//!
//! Tudo o que sai daqui é estado reconstruível. Nada de regra de firewall ou
//! configuração de adaptador: isso é ajuste do usuário, não lixo.

use crate::sys;

/// Limpa o cache DNS pelos dois caminhos: o cmdlet cobre o resolver novo e o
/// `ipconfig /flushdns` cobre máquinas onde o módulo DnsClient não carrega.
pub fn flush_dns() -> bool {
    let cmdlet = sys::run_powershell("Clear-DnsClientCache")
        .map(|out| out.status.success())
        .unwrap_or(false);
    let ipconfig = sys::run("ipconfig.exe", &["/flushdns"])
        .map(|out| out.status.success())
        .unwrap_or(false);
    cmdlet || ipconfig
}

/// Esvazia a tabela ARP. `netsh ... delete arpcache` está obsoleto no Windows 11,
/// então o caminho principal é `Remove-NetNeighbor` e o netsh fica de reserva.
pub fn clear_arp() -> bool {
    let neighbor = sys::run_powershell(
        "Get-NetNeighbor -ErrorAction SilentlyContinue | Remove-NetNeighbor -Confirm:$false -ErrorAction SilentlyContinue",
    )
    .map(|out| out.status.success())
    .unwrap_or(false);
    if neighbor {
        return true;
    }
    sys::run("netsh.exe", &["interface", "ip", "delete", "arpcache"])
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Solta e pede de novo o endereço ao DHCP.
pub fn renew_dhcp() -> bool {
    let _ = sys::run("ipconfig.exe", &["/release"]);
    sys::run("ipconfig.exe", &["/renew"])
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Reinicia a pilha Winsock. Só tem efeito completo depois do reboot.
pub fn reset_winsock() -> bool {
    sys::run("netsh.exe", &["winsock", "reset"])
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Reinicia o TCP/IP. Só tem efeito completo depois do reboot.
pub fn reset_tcpip() -> bool {
    sys::run("netsh.exe", &["int", "ip", "reset"])
        .map(|out| out.status.success())
        .unwrap_or(false)
}

/// Quantidade de entradas no cache DNS, para o resumo da tela.
pub fn dns_entry_count() -> usize {
    let Ok(out) = sys::run_powershell(
        "(Get-DnsClientCache -ErrorAction SilentlyContinue | Measure-Object).Count",
    ) else {
        return 0;
    };
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<usize>()
        .unwrap_or(0)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WifiProfile {
    pub name: String,
}

/// Perfis Wi-Fi gravados na máquina.
///
/// Vem da API WLAN, não de `netsh wlan show profiles`: a saída do netsh é
/// traduzida ("Todos os Perfis de Usuários: …") e o parse quebra em qualquer
/// Windows que não esteja em inglês.
#[cfg(windows)]
pub fn wifi_profiles() -> Vec<WifiProfile> {
    use windows_sys::Win32::NetworkManagement::WiFi::{
        WlanCloseHandle, WlanEnumInterfaces, WlanFreeMemory, WlanGetProfileList, WlanOpenHandle,
        WLAN_INTERFACE_INFO_LIST,
    };

    let mut out = Vec::new();
    unsafe {
        let mut negotiated = 0u32;
        let mut handle: windows_sys::Win32::Foundation::HANDLE = std::ptr::null_mut();
        // 2 = cliente Windows Vista ou superior.
        if WlanOpenHandle(2, std::ptr::null(), &mut negotiated, &mut handle) != 0 {
            return out;
        }

        let mut list: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
        if WlanEnumInterfaces(handle, std::ptr::null(), &mut list) == 0 && !list.is_null() {
            let count = (*list).dwNumberOfItems as usize;
            let interfaces = std::slice::from_raw_parts((*list).InterfaceInfo.as_ptr(), count);
            for interface in interfaces {
                let mut profiles: *mut windows_sys::Win32::NetworkManagement::WiFi::WLAN_PROFILE_INFO_LIST =
                    std::ptr::null_mut();
                if WlanGetProfileList(handle, &interface.InterfaceGuid, std::ptr::null(), &mut profiles) != 0
                    || profiles.is_null()
                {
                    continue;
                }
                let total = (*profiles).dwNumberOfItems as usize;
                let items = std::slice::from_raw_parts((*profiles).ProfileInfo.as_ptr(), total);
                for item in items {
                    let raw = &item.strProfileName;
                    let len = raw.iter().position(|c| *c == 0).unwrap_or(raw.len());
                    let name = String::from_utf16_lossy(&raw[..len]);
                    if !name.is_empty() && !out.iter().any(|p: &WifiProfile| p.name == name) {
                        out.push(WifiProfile { name });
                    }
                }
                WlanFreeMemory(profiles as *const _);
            }
            WlanFreeMemory(list as *const _);
        }
        WlanCloseHandle(handle, std::ptr::null());
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

#[cfg(not(windows))]
pub fn wifi_profiles() -> Vec<WifiProfile> {
    Vec::new()
}

/// Apaga um perfil Wi-Fi gravado. A senha do perfil vai junto.
pub fn delete_wifi_profile(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') || name.contains('"') {
        return false;
    }
    sys::run("netsh.exe", &["wlan", "delete", "profile", &format!("name={name}")])
        .map(|out| out.status.success())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recusa_nome_de_perfil_com_caractere_de_controle() {
        assert!(!delete_wifi_profile(""));
        assert!(!delete_wifi_profile("casa\0"));
        assert!(!delete_wifi_profile("ca\"sa"));
    }

    #[test]
    fn lista_de_perfis_nao_repete_nome() {
        let perfis = wifi_profiles();
        for (i, perfil) in perfis.iter().enumerate() {
            assert!(!perfis[i + 1..].iter().any(|p| p.name == perfil.name));
        }
    }
}
