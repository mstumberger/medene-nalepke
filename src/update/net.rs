//! Omrežje: samo HTTPS, samo znani strežniki, nekaj preusmeritev in stroge omejitve velikosti in časa.
use super::Fault;
use std::io::Read;
use std::time::Duration;

pub const API_HOST: &str = "api.github.com";
/// Prenos se začne na github.com; druga dva sta strežnika datotek, ki ju navaja dokumentacija GitHub.
pub const DOWNLOAD_HOSTS: [&str; 3] = ["github.com", "release-assets.githubusercontent.com", "objects.githubusercontent.com"];
pub const USER_AGENT: &str = concat!("medene-nalepke/", env!("CARGO_PKG_VERSION"));
const MAX_REDIRECTS: usize = 3;
const MAX_URL: usize = 4096;

/// Odgovor na eno zahtevo, brez sledenja preusmeritvam.
pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: Box<dyn Read>,
}

/// Ena zahteva GET. Preusmeritve in omejitve preverja `fetch`, da veljajo za vsako izvedbo.
pub trait Net: Send + Sync {
    /// `Err`: strežnik ni dosegljiv ali povezava ni varna.
    fn get(&self, url: &str, limit: Duration) -> Result<Reply, ()>;
}

/// Ime strežnika iz naslova, ki je natanko oblike `https://strežnik/...`: brez uporabnika, vrat in
/// znakov, ki bi jih drug razčlenjevalnik lahko razumel drugače.
pub fn https_host(url: &str) -> Option<&str> {
    if url.len() > MAX_URL || !url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\') {
        return None;
    }
    let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-';
    (!host.is_empty() && host.bytes().all(plain)).then_some(host)
}

/// Prenese naslov; vsak skok mora biti HTTPS na enega od strežnikov `hosts`.
pub fn fetch(net: &dyn Net, url: &str, hosts: &[&str], limit: Duration) -> Result<Box<dyn Read>, Fault> {
    let mut url = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        if !https_host(&url).is_some_and(|h| hosts.contains(&h)) {
            return Err(Fault::Answer);
        }
        let reply = net.get(&url, limit).map_err(|()| Fault::Offline)?;
        match reply.status {
            200 => return Ok(reply.body),
            301 | 302 | 303 | 307 | 308 => url = reply.location.ok_or(Fault::Answer)?,
            403 | 429 => return Err(Fault::Busy),
            _ => return Err(Fault::Answer),
        }
    }
    Err(Fault::Answer)
}

/// Prebere majhen odgovor; večji od `max` je napaka, ki se opazi že med branjem.
pub fn read_small(body: Box<dyn Read>, max: u64) -> Result<Vec<u8>, Fault> {
    let mut out = Vec::new();
    body.take(max + 1).read_to_end(&mut out).map_err(|_| Fault::Broken)?;
    if out.len() as u64 > max {
        return Err(Fault::Answer);
    }
    Ok(out)
}

/// Pravo omrežje.
pub struct Https {
    agent: ureq::Agent,
}

impl Default for Https {
    fn default() -> Https {
        Https::with_roots(ureq::tls::RootCerts::WebPki)
    }
}

impl Https {
    /// Zaupa samo danim korenskim potrdilom (drugačna so le za preizkus z lastnim strežnikom).
    pub fn with_roots(roots: ureq::tls::RootCerts) -> Https {
        // preverjanje potrdil je privzeto vklopljeno in se ga nikjer ne izklopi
        let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::Rustls).root_certs(roots).build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .https_only(true)
            // preusmeritve preveri `fetch`
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .user_agent(USER_AGENT)
            // zahtev je le nekaj; povezava, ki jo je strežnik medtem zaprl, ne sme pokvariti naslednje
            .max_idle_connections(0)
            .timeout_resolve(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_per_read(Some(Duration::from_secs(30)))
            .build()
            .new_agent();
        Https { agent }
    }
}

impl Net for Https {
    fn get(&self, url: &str, limit: Duration) -> Result<Reply, ()> {
        let accept = if https_host(url) == Some(API_HOST) { "application/vnd.github+json" } else { "application/octet-stream" };
        let request = self.agent.get(url).header("Accept", accept).config().timeout_global(Some(limit)).build();
        let reply = request.call().map_err(|_| ())?;
        let location = reply.headers().get("location").and_then(|v| v.to_str().ok()).map(str::to_string);
        Ok(Reply { status: reply.status().as_u16(), location, body: Box::new(reply.into_body().into_reader()) })
    }
}
