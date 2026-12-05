//! Which addresses a local port is listening on (the Windows TCP tables).

#[cfg(windows)]
pub fn listen_addresses(port: u16) -> Option<Vec<String>> {
    use windows::Win32::NetworkManagement::IpHelper::*;
    use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    let mut out = vec![];
    unsafe {
        // IPv4
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(None, &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0);
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedTcpTable(Some(buf.as_mut_ptr() as *mut _), &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) == 0 {
                let table = &*(buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
                for r in rows {
                    if u16::from_be((r.dwLocalPort & 0xffff) as u16) == port {
                        out.push(std::net::Ipv4Addr::from(u32::from_be(r.dwLocalAddr)).to_string());
                    }
                }
            } else { return None; }
        }
        // IPv6
        let mut size = 0u32;
        let _ = GetExtendedTcpTable(None, &mut size, false, AF_INET6.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0);
        if size > 0 {
            let mut buf = vec![0u8; size as usize];
            if GetExtendedTcpTable(Some(buf.as_mut_ptr() as *mut _), &mut size, false, AF_INET6.0 as u32, TCP_TABLE_OWNER_PID_LISTENER, 0) == 0 {
                let table = &*(buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID);
                let rows = std::slice::from_raw_parts(table.table.as_ptr(), table.dwNumEntries as usize);
                for r in rows {
                    if u16::from_be((r.dwLocalPort & 0xffff) as u16) == port {
                        let ip = std::net::Ipv6Addr::from(r.ucLocalAddr);
                        out.push(if ip.is_unspecified() { "::".into() } else { ip.to_string() });
                    }
                }
            }
        }
    }
    Some(out)
}

#[cfg(not(windows))]
pub fn listen_addresses(_port: u16) -> Option<Vec<String>> { None }
