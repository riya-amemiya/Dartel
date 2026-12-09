use crate::Remote;
use crate::to_toml::quoted;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Host {
    pub name: String,
    pub address: String,
}

fn port(text: &str) -> Result<u16, String> {
    text.parse()
        .ok()
        .filter(|port| *port > 0)
        .ok_or_else(|| format!("`{text}` is not a port"))
}

pub fn split_host(text: &str) -> Result<(String, Option<u16>), String> {
    let (host, port) = match text.strip_prefix('[') {
        Some(rest) => match rest.split_once(']') {
            Some((host, "")) => (host, None),
            Some((host, after)) => match after.strip_prefix(':') {
                Some(number) => (host, Some(port(number)?)),
                None => return Err(format!("`{text}` is not a host")),
            },
            None => return Err(format!("`{text}` is not a host")),
        },
        None => match text.split_once(':') {
            Some((host, number)) if !number.contains(':') => (host, Some(port(number)?)),
            _ => (text, None),
        },
    };
    if host.is_empty()
        || host.starts_with('#')
        || host
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "[]/".contains(c))
    {
        return Err(format!("`{text}` is not a host"));
    }
    Ok((host.to_owned(), port))
}

pub(crate) fn written(hosts: &[Host]) -> String {
    format!(
        "[{}]",
        hosts
            .iter()
            .map(|host| format!(
                "{{ name = {}, address = {} }}",
                quoted(&host.name),
                quoted(&host.address)
            ))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

impl Remote {
    pub fn resolve(&self, address: &str) -> Result<(String, u16), String> {
        split_host(address).map(|(host, port)| (host, port.unwrap_or(self.port)))
    }

    #[must_use]
    pub fn knows(&self, host: &str, port: u16) -> bool {
        self.hosts.iter().any(|saved| {
            self.resolve(&saved.address)
                .is_ok_and(|(known, number)| known == host && number == port)
        })
    }
}
