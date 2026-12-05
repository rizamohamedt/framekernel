use crate::{Error, Result, workspace::Workspace};
use rusqlite::{
    Connection, OpenFlags,
    hooks::{AuthAction, AuthContext, Authorization},
    limits::Limit,
    types::ValueRef,
};
use serde_json::{Value, json};

fn authorize(ctx: AuthContext<'_>) -> Authorization {
    let allowed = match ctx.action {
        AuthAction::Select => true,
        AuthAction::Read { table_name, .. } => matches!(
            table_name,
            "datasets"
                | "videos"
                | "dataset_videos"
                | "annotations"
                | "sections"
                | "video_tags"
                | "inference_runs"
                | "batch_frames"
                | "batches"
                | "artifacts"
        ),
        AuthAction::Function { function_name } => matches!(
            function_name,
            "count"
                | "avg"
                | "sum"
                | "min"
                | "max"
                | "round"
                | "lower"
                | "upper"
                | "like"
                | "coalesce"
                | "abs"
        ),
        _ => false,
    };
    if allowed {
        Authorization::Allow
    } else {
        Authorization::Deny
    }
}

impl Workspace {
    pub fn query_metadata(&self, sql: &str) -> Result<Value> {
        if sql.len() > 8192 {
            return Err(Error::Invalid("query exceeds 8192 bytes".into()));
        }
        let mut db = Connection::open_with_flags(
            self.root().join(".framekernel/metadata.db"),
            OpenFlags::SQLITE_OPEN_READ_ONLY,
        )?;
        db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 65536)?;
        db.set_limit(Limit::SQLITE_LIMIT_COLUMN, 32)?;
        db.set_limit(Limit::SQLITE_LIMIT_EXPR_DEPTH, 32)?;
        db.authorizer(Some(authorize))?;
        let mut budget = 2000;
        db.progress_handler(
            1000,
            Some(move || {
                budget -= 1;
                budget <= 0
            }),
        )?;
        let mut statement = db.prepare(sql)?;
        if !statement.readonly() || statement.column_count() == 0 {
            return Err(Error::Invalid("expected a read-only metadata query".into()));
        }
        let columns: Vec<String> = statement.column_names().map(|s| s.to_string()).collect();
        let mut cursor = statement.query([])?;
        let mut rows = Vec::new();
        let mut bytes = 0;
        while let Some(row) = cursor.next()? {
            if rows.len() == 100 {
                return Ok(json!({"columns":columns,"rows":rows,"truncated":true}));
            }
            let mut values = Vec::new();
            for idx in 0..columns.len() {
                let value = match row.get_ref(idx)? {
                    ValueRef::Null => Value::Null,
                    ValueRef::Integer(v) => json!(v),
                    ValueRef::Real(v) => json!(v),
                    ValueRef::Text(s) => {
                        bytes += s.len();
                        if bytes > 131072 {
                            return Err(Error::Invalid("result exceeds 128 KiB of text".into()));
                        }
                        json!(String::from_utf8_lossy(s))
                    }
                    ValueRef::Blob(_) => {
                        return Err(Error::Invalid("blob results are unsupported".into()));
                    }
                };
                values.push(value);
            }
            rows.push(values);
        }
        Ok(json!({"columns":columns,"rows":rows,"truncated":false}))
    }
}
