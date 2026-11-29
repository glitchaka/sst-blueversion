//! Native, read-only Task Scheduler 2.0 COM queries shared by sys tasks and task.
use crate::core::CommandOutput;
use anyhow::Result;

pub fn query(args: &[String]) -> Result<CommandOutput> {
    const USAGE: &str = "sys tasks [NOMBRE|RUTA] [--verbose] [--csv|--json|--xml]\n";
    let (mut name, mut verbose, mut csv, mut json, mut xml) = (None, false, false, false, false);
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(CommandOutput::ok(USAGE)),
            "--verbose" => verbose = true,
            "--csv" => csv = true,
            "--json" => json = true,
            "--xml" => xml = true,
            v if !v.starts_with('-') && name.is_none() => name = Some(v.to_owned()),
            _ => return Ok(CommandOutput::error(USAGE, 2)),
        }
    }
    if [csv, json, xml].into_iter().filter(|v| *v).count() > 1 || (xml && name.is_none()) {
        return Ok(CommandOutput::error(USAGE, 2));
    }
    #[cfg(windows)]
    {
        let name = name.clone();
        // A fresh worker owns its COM apartment; join synchronously before returning.
        std::thread::spawn(move || native::query(name.as_deref(), verbose, csv, json, xml))
            .join().map_err(|_| anyhow::anyhow!("Task Scheduler: fallo del hilo COM"))?
    }
    #[cfg(not(windows))]
    {
        let _ = (name, verbose, csv, json, xml);
        Ok(CommandOutput::error("Task Scheduler requiere Windows", 1))
    }
}

#[cfg(windows)]
mod native {
    use super::*;
    use std::fmt::Write;
    use windows::{
        core::{BSTR, Interface},
        Win32::System::{
            Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED},
            TaskScheduler::{ITaskService, ITaskFolder, IRegisteredTask, IExecAction, TaskScheduler},
            Variant::VARIANT,
        },
    };

    struct Apartment;
    impl Drop for Apartment { fn drop(&mut self) { unsafe { CoUninitialize() } } }

    #[derive(serde::Serialize)]
    struct Row {
        path: String,
        state: Option<String>,
        enabled: Option<bool>,
        last_run_local: Option<String>,
        next_run_local: Option<String>,
        last_result: Option<i32>,
        user: Option<String>,
        actions: Option<String>,
    }

    fn date(value: f64) -> Option<String> {
        if !value.is_finite() || value <= 0.0 || value > 2_958_465.0 { return None; }
        let base = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?.and_hms_opt(0,0,0)?;
        Some(base.checked_add_signed(chrono::Duration::seconds((value * 86400.0).round() as i64))?.format("%Y-%m-%d %H:%M:%S").to_string())
    }

    fn display(v: Option<&str>) -> &str { v.filter(|s| !s.is_empty()).unwrap_or("—") }
    fn cell(v: &str) -> String { v.replace(['\r','\n','\t'], " ") }

    fn row(task: &IRegisteredTask, detail: bool) -> Result<Row> {
        unsafe {
            let path = task.Path()?.to_string();
            let state = task.State().ok().map(|s| match s.0 {
                0 => "Desconocido", 1 => "Deshabilitada", 2 => "En cola", 3 => "Lista", 4 => "En ejecución", _ => "Otro",
            }.to_owned());
            let mut user = None;
            let mut actions = None;
            if detail {
                if let Ok(def) = task.Definition() {
                    if let Ok(p) = def.Principal() {
                        let mut value = BSTR::default();
                        if p.UserId(&mut value).is_ok() && !value.is_empty() { user = Some(value.to_string()); }
                        else if p.GroupId(&mut value).is_ok() && !value.is_empty() { user = Some(value.to_string()); }
                    }
                    if let Ok(list) = def.Actions() {
                        let mut count = 0;
                        if list.Count(&mut count).is_ok() {
                            let mut values = Vec::new();
                            for i in 1..=count {
                                if let Ok(action) = list.get_Item(i) {
                                    if let Ok(exec) = action.cast::<IExecAction>() {
                                        let mut path = BSTR::default();
                                        let mut args = BSTR::default();
                                        if exec.Path(&mut path).is_ok() {
                                            let _ = exec.Arguments(&mut args);
                                            values.push(format!("{} {}", path, args).trim().to_owned());
                                        } else { values.push("Exec (ruta no disponible)".into()); }
                                    } else { values.push("Acción no Exec (consultar XML)".into()); }
                                } else { values.push("Acción no accesible".into()); }
                            }
                            actions = Some(values.join(" | "));
                        }
                    }
                }
            }
            Ok(Row {
                path, state, enabled: task.Enabled().ok().map(|v| v.0 != 0),
                last_run_local: task.LastRunTime().ok().and_then(date),
                next_run_local: task.NextRunTime().ok().and_then(date),
                last_result: task.LastTaskResult().ok(), user, actions,
            })
        }
    }

    fn walk(folder: &ITaskFolder, tasks: &mut Vec<IRegisteredTask>, errors: &mut Vec<String>, depth: usize) {
        if depth > 64 { errors.push("Profundidad de carpetas superior a 64".into()); return; }
        unsafe {
            let path = folder.Path().map(|s| s.to_string()).unwrap_or_default();
            match folder.GetTasks(1) {
                Ok(list) => match list.Count() {
                    Ok(count) => for i in 1..=count {
                        match list.get_Item(&VARIANT::from(i)) {
                            Ok(task) => tasks.push(task),
                            Err(e) => errors.push(format!("{path}: tarea {i}: {e}")),
                        }
                    },
                    Err(e) => errors.push(format!("{path}: {e}")),
                },
                Err(e) => errors.push(format!("{path}: {e}")),
            }
            match folder.GetFolders(0) {
                Ok(list) => match list.Count() {
                    Ok(count) => for i in 1..=count {
                        match list.get_Item(&VARIANT::from(i)) {
                            Ok(child) => walk(&child, tasks, errors, depth+1),
                            Err(e) => errors.push(format!("{path}: carpeta {i}: {e}")),
                        }
                    },
                    Err(e) => errors.push(format!("{path}: {e}")),
                },
                Err(e) => errors.push(format!("{path}: {e}")),
            }
        }
    }

    pub fn query(name: Option<&str>, verbose: bool, csv: bool, json: bool, xml: bool) -> Result<CommandOutput> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()?; }
        let _apartment = Apartment;
        let service: ITaskService = unsafe { CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)? };
        let empty = VARIANT::default();
        unsafe { service.Connect(&empty, &empty, &empty, &empty)?; }
        let root = unsafe { service.GetFolder(&BSTR::from("\\"))? };
        let mut tasks = Vec::new();
        let mut errors = Vec::new();
        if let Some(name) = name.filter(|n| n.contains('\\')) {
            let full = if name.starts_with('\\') { name.to_owned() } else { format!("\\{name}") };
            let (folder, task) = full.rsplit_once('\\').unwrap_or(("", &full));
            let folder = unsafe { service.GetFolder(&BSTR::from(if folder.is_empty() { "\\" } else { folder }))? };
            tasks.push(unsafe { folder.GetTask(&BSTR::from(task))? });
        } else {
            walk(&root, &mut tasks, &mut errors, 0);
            if let Some(name) = name {
                tasks.retain(|t| unsafe { t.Name().ok().is_some_and(|s| s.to_string().eq_ignore_ascii_case(name)) });
            }
        }
        if name.is_some() && tasks.is_empty() {
            return Ok(CommandOutput::error(format!("Tarea no encontrada o no accesible: {}", name.unwrap_or_default()), 1));
        }
        if xml {
            if tasks.len()!=1 { return Ok(CommandOutput::error("Nombre ambiguo; indique la ruta completa de la tarea.",2)); }
            return Ok(CommandOutput::ok(unsafe { tasks[0].Xml()? }.to_string()));
        }
        let detail = verbose || name.is_some() || csv || json;
        let mut rows = Vec::new();
        for task in tasks {
            match row(&task, detail) {
                Ok(r) => rows.push(r),
                Err(e) => errors.push(e.to_string()),
            }
        }
        rows.sort_by(|a,b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
        let mut out = String::new();
        if json { out = serde_json::to_string_pretty(&rows)? + "\n"; }
        else if csv {
            out.push_str("path,state,enabled,last_run_local,next_run_local,last_result,user,actions\n");
            for r in &rows {
                let fields = [r.path.clone(),r.state.clone().unwrap_or_default(),r.enabled.map(|v|v.to_string()).unwrap_or_default(),r.last_run_local.clone().unwrap_or_default(),r.next_run_local.clone().unwrap_or_default(),r.last_result.map(|v|format!("0x{:08X}",v as u32)).unwrap_or_default(),r.user.clone().unwrap_or_default(),r.actions.clone().unwrap_or_default()];
                writeln!(out,"{}",fields.iter().map(|s|crate::support::csv::escape(s)).collect::<Vec<_>>().join(","))?;
            }
        } else {
            writeln!(out,"TAREAS PROGRAMADAS\nOrigen: Task Scheduler 2.0 / COM\nTareas: {}\n",rows.len())?;
            if detail {
                for r in &rows {
                    writeln!(out,"{}\nEstado: {}\nHabilitada: {}\nÚltima ejecución (local): {}\nPróxima ejecución (local): {}\nResultado: {}\nUsuario: {}\nAcciones: {}\n",cell(&r.path),display(r.state.as_deref()),r.enabled.map(|v|if v{"Sí"}else{"No"}).unwrap_or("—"),display(r.last_run_local.as_deref()),display(r.next_run_local.as_deref()),r.last_result.map(|v|format!("0x{:08X}",v as u32)).unwrap_or_else(||"—".into()),cell(display(r.user.as_deref())),cell(display(r.actions.as_deref())))?;
                }
            } else {
                let width=rows.iter().map(|r|r.path.chars().count()).max().unwrap_or(4).max(4);
                writeln!(out,"{:<width$}  {:<17}  {:<19}  PRÓXIMA (LOCAL)","RUTA","ESTADO","ÚLTIMA (LOCAL)")?;
                for r in &rows { writeln!(out,"{:<width$}  {:<17}  {:<19}  {}",cell(&r.path),display(r.state.as_deref()),display(r.last_run_local.as_deref()),display(r.next_run_local.as_deref()))?; }
            }
        }
        let status = if errors.is_empty(){0}else{1};
        Ok(CommandOutput { stdout:out, stderr:errors.join("\n"), status })
    }
}
