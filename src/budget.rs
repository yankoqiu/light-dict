use crate::{Result, settings::Profile};
use rusqlite::{Connection, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Unit {
    Requests,
    Characters,
    Tokens,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct Limit {
    pub monthly: bool,
    pub unit: Unit,
    pub max: u64,
}
pub struct Ledger(PathBuf);
pub struct Reservation {
    profile: String,
    month: String,
}
pub struct Usage {
    pub calls: u64,
    pub chars: u64,
    pub tokens: u64,
    pub uncertain: u64,
}
const ERR: &str = "用量统计不可用，已阻止提交";
pub fn month() -> String {
    chrono::Local::now().format("%Y-%m").to_string()
}
fn totals(db: &Connection, id: &str, period: Option<&str>) -> Result<Usage> {
    db.query_row(
        "SELECT coalesce(sum(calls),0), coalesce(sum(chars),0),
                coalesce(sum(tokens),0), coalesce(sum(uncertain),0)
         FROM usage WHERE profile=?1 AND (?2 IS NULL OR month=?2)",
        params![id, period],
        |r| {
            Ok(Usage {
                calls: r.get(0)?,
                chars: r.get(1)?,
                tokens: r.get(2)?,
                uncertain: r.get(3)?,
            })
        },
    )
    .map_err(|_| ERR)
}
impl Ledger {
    pub fn new(dir: &Path) -> Self {
        Self(dir.join("usage.sqlite"))
    }
    fn open(&self) -> Result<Connection> {
        let db = Connection::open(&self.0).map_err(|_| ERR)?;
        db.execute_batch("CREATE TABLE IF NOT EXISTS usage(profile TEXT,month TEXT,calls INTEGER,chars INTEGER,tokens INTEGER,uncertain INTEGER,PRIMARY KEY(profile,month))").map_err(|_|ERR)?;
        Ok(db)
    }
    pub fn usage(&self, id: &str, period: Option<&str>) -> Result<Usage> {
        totals(&self.open()?, id, period)
    }
    pub fn reserve(&self, p: &Profile, month: &str, n: u64) -> Result<Reservation> {
        let mut db = self.open()?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| ERR)?;
        if let Some(l) = p.limit {
            let u = totals(&tx, &p.id, l.monthly.then_some(month))?;
            let amount = match l.unit {
                Unit::Requests => u.calls.saturating_add(1),
                Unit::Characters => u.chars.saturating_add(n),
                Unit::Tokens => return Err("无法准确预估 Token，请改用次数或字符上限"),
            };
            if amount > l.max {
                return Err("已达本机用量上限");
            }
        }
        tx.execute("INSERT INTO usage VALUES(?1,?2,1,?3,0,1) ON CONFLICT(profile,month) DO UPDATE SET calls=calls+1,chars=chars+?3,uncertain=uncertain+1",params![p.id,month,n]).map_err(|_|ERR)?;
        tx.commit().map_err(|_| ERR)?;
        Ok(Reservation {
            profile: p.id.clone(),
            month: month.into(),
        })
    }
    pub fn complete(&self, r: Reservation, tokens: u64) -> Result<()> {
        self.open()?.execute("UPDATE usage SET uncertain=uncertain-1,tokens=tokens+?1 WHERE profile=?2 AND month=?3",params![tokens,r.profile,r.month]).map_err(|_|ERR)?;
        Ok(())
    }
}
