use super::*;
use rusqlite::{functions::FunctionFlags, params, OptionalExtension};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub(crate) struct Node {
    pub path: String,
    pub folder: bool,
    pub modified: String,
    pub size: u64,
    pub color: String,
    pub icon: String,
    pub tags: Vec<String>,
    pub version: String,
    pub hash: String,
    pub deleted: bool,
    pub stamp: String,
}
impl Node {
    pub fn key(&self) -> String {
        format!("files/{}{}", self.path, if self.folder { "/" } else { "" })
    }
    pub fn folder(path: &str) -> Self {
        Self {
            path: path.into(),
            folder: true,
            ..Default::default()
        }
    }
}
pub fn init(db: &Connection) -> Result<String> {
    db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=NORMAL;
 CREATE TABLE IF NOT EXISTS settings(id TEXT PRIMARY KEY,val TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS nodes(path TEXT PRIMARY KEY,parent TEXT,name TEXT,folder INTEGER,deleted INTEGER,stamp TEXT,body TEXT);
 CREATE INDEX IF NOT EXISTS folder_items ON nodes(parent,deleted,folder,name COLLATE NOCASE);
 CREATE INDEX IF NOT EXISTS by_stamp ON nodes(stamp);
 CREATE TABLE IF NOT EXISTS tags(id TEXT PRIMARY KEY,name TEXT,color TEXT,deleted INTEGER,stamp TEXT);
 CREATE TABLE IF NOT EXISTS mappings(path TEXT PRIMARY KEY,local TEXT UNIQUE);
 CREATE TABLE IF NOT EXISTS repos(local TEXT PRIMARY KEY COLLATE NOCASE, trusted INTEGER NOT NULL DEFAULT 0,
 mode TEXT NOT NULL DEFAULT 'draft', color TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '[]',
 branch TEXT NOT NULL DEFAULT '', error TEXT NOT NULL DEFAULT '');
 CREATE TABLE IF NOT EXISTS git_accounts(id TEXT PRIMARY KEY,profile TEXT NOT NULL,secret BLOB);
 CREATE TABLE IF NOT EXISTS git_ssh_keys(account TEXT PRIMARY KEY,secret BLOB NOT NULL);
 CREATE TABLE IF NOT EXISTS git_bindings(local TEXT COLLATE NOCASE,remote TEXT,url TEXT,account TEXT,PRIMARY KEY(local,remote));
 CREATE TABLE IF NOT EXISTS git_preferences(local TEXT PRIMARY KEY COLLATE NOCASE,selected TEXT NOT NULL,inherit INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS git_roots(cloud TEXT PRIMARY KEY COLLATE NOCASE,local TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS one_way(path TEXT PRIMARY KEY,mode TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS multipart_uploads(key TEXT PRIMARY KEY,upload_id TEXT NOT NULL,hash TEXT NOT NULL,size INTEGER NOT NULL,chunk INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS transfers(path TEXT PRIMARY KEY,root TEXT NOT NULL,parent TEXT,name TEXT,folder INTEGER,body TEXT,phase TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS transfers_root ON transfers(root);
 CREATE INDEX IF NOT EXISTS transfers_parent ON transfers(parent);
 CREATE TABLE IF NOT EXISTS base(path TEXT PRIMARY KEY,version TEXT,stamp TEXT,hash TEXT);
 CREATE TABLE IF NOT EXISTS recent(path TEXT PRIMARY KEY,time INTEGER);
 CREATE TABLE IF NOT EXISTS pending(seq INTEGER PRIMARY KEY AUTOINCREMENT,body TEXT);
 CREATE TABLE IF NOT EXISTS cursors(device TEXT PRIMARY KEY,seq INTEGER,etag TEXT);
 INSERT OR IGNORE INTO tags VALUES('red','定稿交付','#EF4444',0,''),('orange','进行中','#F59E0B',0,''),('purple','待审阅','#8B5CF6',0,''),('cyan','灵感参考','#06B6D4',0,''),('green','财务合同','#10B981',0,'');")?;
    notes::init(db)?;
    db.execute(
        "INSERT OR IGNORE INTO settings VALUES('device',?)",
        [uuid()],
    )?;
    Ok(
        db.query_row("SELECT val FROM settings WHERE id='device'", [], |r| {
            r.get(0)
        })?,
    )
}
pub fn mappings(db: &Connection) -> Result<Vec<(String, String)>> {
    let mut q = db.prepare("SELECT path,local FROM mappings ORDER BY path")?;
    let rows = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
pub fn state(db: &Connection) -> Result<Value> {
    let mut q = db.prepare("SELECT id,name,color FROM tags WHERE deleted=0")?;
    let tags=q.query_map([],|r|Ok(json!({"id":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?,"color":r.get::<_,String>(2)?})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let mut q = db.prepare("SELECT m.path,m.local,coalesce(o.mode,'both'),coalesce((SELECT local FROM git_roots WHERE cloud=m.path),'') FROM mappings m LEFT JOIN one_way o USING(path) ORDER BY m.path")?;
    let maps = q
        .query_map([], |r| {
            let root = r.get::<_, String>(3)?;
            Ok(
                json!({"path":r.get::<_,String>(0)?,"local":r.get::<_,String>(1)?,
            "mode":r.get::<_,String>(2)?,"git":!root.is_empty(),"gitRoot":root}),
            )
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"tags":tags,"mappings":maps}))
}
pub fn folders(db: &Connection, p: &Value) -> Result<Value> {
    let path = s(p, "path");
    let total: i64 = db.query_row(
        "SELECT count(*) FROM nodes WHERE parent=? AND folder=1 AND deleted=0",
        [path],
        |r| r.get(0),
    )?;
    let mut q=db.prepare("SELECT path,name FROM nodes WHERE parent=? AND folder=1 AND deleted=0 ORDER BY name COLLATE NOCASE,path LIMIT 200 OFFSET ?")?;
    let items = q
        .query_map(params![path, p["offset"].as_u64().unwrap_or(0)], |r| {
            Ok(json!({"path":r.get::<_,String>(0)?,"name":r.get::<_,String>(1)?}))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!({"items":items,"total":total}))
}
pub fn list(db: &Connection, p: &Value, trash: bool) -> Result<Value> {
    list_page(db, p, trash, false)
}

pub(crate) fn list_page(db: &Connection, p: &Value, trash: bool, projects: bool) -> Result<Value> {
    let project_only = projects && s(p, "op") == "projectList";
    let path = s(p, if project_only { "relative" } else { "path" });
    let query = s(p, "query").trim();
    let tag = s(p, "tagId");
    let mut filter = format!("deleted={} ", trash as i32);
    let recent = s(p, "scope") == "recent";
    let linked = s(p, "scope") == "linked";
    if linked {
        filter.push_str("AND path=?1")
    } else if trash {
        filter.push_str("AND folder=0")
    } else if recent {
        filter.push_str("AND path IN (SELECT path FROM recent)")
    } else if s(p, "scope") != "tag" && tag.is_empty() {
        if query.is_empty() {
            filter.push_str("AND parent=?1")
        } else if !path.is_empty() {
            if projects && !project_only {
                filter.push_str("AND (local_only=2 OR (path>=?1||'/' AND path<?1||'0'))")
            } else {
                filter.push_str("AND path>=?1||'/' AND path<?1||'0'")
            }
        }
    }
    filter.push_str(" AND (?2='' OR instr(lower(name),lower(?2))>0) AND (?3='' OR EXISTS(SELECT 1 FROM json_each(body,'$.tags') WHERE value=?3))");
    let dir = if p["desc"] == true { "DESC" } else { "ASC" };
    let order = if s(p, "sort") == "type" {
        db.create_scalar_function(
            "file_extension",
            1,
            FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
            |ctx| {
                let name = ctx.get::<String>(0)?;
                Ok(Path::new(&name)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .unwrap_or_default()
                    .to_lowercase())
            },
        )?;
        format!("folder DESC,CASE WHEN folder=0 THEN file_extension(name) END {dir},name COLLATE NOCASE")
    } else if recent {
        "(SELECT time FROM recent WHERE recent.path=nodes.path) DESC".to_owned()
    } else {
        let col = match s(p, "sort") {
            "size" => "json_extract(body,'$.size')",
            "modified" => "json_extract(body,'$.modified')",
            _ => "name COLLATE NOCASE",
        };
        format!("folder DESC,{col} {dir}")
    };
    // Project paths are local selection keys, never OSS object names.
    let mut source = String::from(
        "SELECT path,parent,name,folder,deleted,body,0 AS local_only,'' AS root,'' AS rel FROM nodes",
    );
    if !linked && !trash && !recent && tag.is_empty() {
        source.push_str(" UNION ALL SELECT t.path,t.parent,t.name,t.folder,0,t.body,1,'','' FROM transfers t
            WHERE t.body IS NOT NULL AND NOT EXISTS(SELECT 1 FROM nodes n WHERE n.path=t.path AND n.deleted=0)");
    }
    if projects {
        let key = if project_only {
            "rel"
        } else if cfg!(target_os = "macos") {
            "root||'/'||rel"
        } else {
            "replace(root,char(92),'/')||'/'||rel"
        };
        let hits = format!(
            "SELECT {key} AS path,'' AS parent,name,folder,0 AS deleted,
            json_object('size',size,'modified',modified) AS body,2 AS local_only,root,rel
            FROM project_files JOIN search_roots USING(root)
            WHERE instr(lower(name),lower(?2))>0"
        );
        if project_only {
            source = hits;
        } else {
            source.push_str(" UNION ALL ");
            source.push_str(&hits);
        }
    }
    let source = format!("({source})");
    let limit = p["limit"].as_u64().unwrap_or(200).clamp(1, 500);
    let reveal = s(p, "reveal");
    let (total, offset): (i64, u64) = if reveal.is_empty() {
        let count = db.query_row(
            &format!("SELECT count(*) FROM {source} AS nodes WHERE {filter}"),
            [path, query, tag],
            |r| r.get(0),
        )?;
        (count, p["offset"].as_u64().unwrap_or(0))
    } else {
        // Rank the selection with the exact same sort used by the page query.
        let (count, index): (i64, u64) = db.query_row(
            &format!(
                "SELECT count(*),coalesce(max(CASE WHEN path=?4 THEN pos END),0)
              FROM (SELECT path,row_number() OVER(ORDER BY {order},path)-1 AS pos
              FROM {source} AS nodes WHERE {filter})"
            ),
            [path, query, tag, reveal],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        (count, index / limit * limit)
    };
    let mut q = db.prepare(&format!(
        "SELECT body,name,
        EXISTS(SELECT 1 FROM base b WHERE b.path=nodes.path),
        EXISTS(SELECT 1 FROM mappings m WHERE m.path=nodes.path),local_only,
        coalesce((SELECT phase FROM transfers t WHERE t.path=nodes.path),
           CASE WHEN folder AND EXISTS(SELECT 1 FROM transfers t
             WHERE t.path>=nodes.path||'/' AND t.path<nodes.path||'0'
               AND t.phase NOT IN ('仅本机','仅云端','Git')) THEN '同步未完成' ELSE '' END),
        (SELECT coalesce(nullif(r.branch,''),'Git') FROM git_roots g LEFT JOIN repos r ON r.local=g.local WHERE g.cloud=nodes.path),
        (SELECT local FROM git_roots WHERE cloud=nodes.path),root,rel,nodes.path,nodes.folder
        FROM (SELECT * FROM {source} AS nodes WHERE {filter} ORDER BY {order},path LIMIT ?4 OFFSET ?5) AS nodes"
    ))?;
    let mut rows = q.query(params![path, query, tag, limit, offset])?;
    let mut items = vec![];
    while let Some(r) = rows.next()? {
        let n: Node = serde_json::from_str(&r.get::<_, String>(0)?)?;
        if r.get::<_, i64>(4)? == 2 {
            items.push(json!({
                "name":r.get::<_,String>(1)?,"path":r.get::<_,String>(10)?,"folder":r.get::<_,bool>(11)?,
                "projectRoot":r.get::<_,String>(8)?,"projectPath":r.get::<_,String>(9)?,
                "size":n.size,"modified":n.modified,"color":"","icon":"","tags":[],
                "local":true,"mapped":false,"localOnly":true,"syncStatus":""
            }));
            continue;
        }
        let local_only = r.get::<_, bool>(4)?;
        let status = if trash {
            String::new()
        } else {
            r.get::<_, String>(5)?
        };
        items.push(json!({
            "path":n.path,"name":r.get::<_,String>(1)?,"folder":n.folder,
            "size":n.size,"modified":n.modified,"color":n.color,"icon":n.icon,"tags":n.tags,
            "local":local_only||r.get::<_,bool>(2)?,"mapped":r.get::<_,bool>(3)?,
            "localOnly":local_only,"syncStatus":status,"gitBranch":r.get::<_,Option<String>>(6)?.unwrap_or_default(),
            "gitRoot":r.get::<_,Option<String>>(7)?.unwrap_or_default()
        }));
    }
    Ok(json!({"total":total,"items":items,"offset":offset}))
}
impl Drive {
    pub(crate) fn find(&self, path: &str) -> Result<Option<Node>> {
        let row: Option<String> = self
            .db
            .query_row("SELECT body FROM nodes WHERE path=?", [path], |r| r.get(0))
            .optional()?;
        Ok(row.map(|x| serde_json::from_str(&x)).transpose()?)
    }
    pub(crate) fn live(&self, path: &str) -> Result<Node> {
        self.find(path)?
            .filter(|n| !n.deleted)
            .context("找不到云端项目，请刷新")
    }
    pub(crate) fn subtree(&self, path: &str) -> Result<Vec<Node>> {
        let mut q=self.db.prepare("SELECT body FROM nodes WHERE deleted=0 AND (path=?1 OR (path>=?1||'/' AND path<?1||'0')) ORDER BY path")?;
        let mut rows = q.query([path])?;
        let mut out = vec![];
        while let Some(r) = rows.next()? {
            out.push(serde_json::from_str(&r.get::<_, String>(0)?)?)
        }
        Ok(out)
    }
    pub fn local(&self, path: &str) -> Result<String> {
        Ok(self
            .db
            .query_row("SELECT local FROM mappings WHERE path=?", [path], |r| {
                r.get(0)
            })?)
    }
}
