use crate::{Result, settings::*};
pub trait Secrets {
    fn get(&self, key: &str) -> Result<String>;
    fn put(&mut self, key: &str, val: &str) -> Result<()>;
    fn delete(&mut self, key: &str) -> Result<()>;
}
fn account(p: &Profile) -> Result<String> {
    Ok(format!("{}|{}", p.id, p.endpoint()?))
}
pub fn load_key(store: &impl Secrets, p: &Profile) -> Result<String> {
    if let Some(key) = &p.credential_ref {
        if *key != account(p)? {
            return Err("地址已变更，请重新设置密钥");
        }
        store.get(key)
    } else if p.kind == Kind::Chat && loopback(&p.endpoint()?) {
        Ok(String::new())
    } else {
        Err("请先在设置中填写密钥")
    }
}
pub fn update_key(
    store: &mut impl Secrets,
    old: Option<&Profile>,
    p: &mut Profile,
    secret: &str,
) -> Result<()> {
    let account = account(p)?;
    let previous = old.and_then(|o| o.credential_ref.as_ref());
    p.credential_ref = if !secret.is_empty() {
        store.put(&account, secret)?;
        Some(account.clone())
    } else {
        previous.filter(|k| **k == account).cloned()
    };
    if let Some(key) = previous
        && key != &account
    {
        store.delete(key)?;
    }
    Ok(())
}
#[cfg(feature = "desktop")]
pub struct Vault;
#[cfg(feature = "desktop")]
fn entry(key: &str) -> Result<keyring::Entry> {
    keyring::Entry::new("LightDict", key).map_err(|_| "系统凭据库不可用")
}
#[cfg(feature = "desktop")]
impl Secrets for Vault {
    fn get(&self, key: &str) -> Result<String> {
        entry(key)?
            .get_password()
            .map_err(|_| "无法读取密钥，请重新授权")
    }
    fn put(&mut self, key: &str, val: &str) -> Result<()> {
        entry(key)?
            .set_password(val)
            .map_err(|_| "无法写入系统凭据库")
    }
    fn delete(&mut self, key: &str) -> Result<()> {
        match entry(key)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            _ => Err("无法删除系统凭据"),
        }
    }
}
