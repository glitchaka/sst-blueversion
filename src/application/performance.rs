//! Windows Performance Data Helper (PDH). Enumerates real local performance objects
//! and samples formatted counter values; no shell wrappers and no assumed English names.
use anyhow::Result;
use crate::core::CommandOutput;
const USAGE:&str="sys perf objects [--csv|--json]\nsys perf counters OBJETO [--csv|--json]\nsys perf sample RUTA [RUTA...] [--english] [--count N] [--interval MS] [--csv|--json]\nEjemplo: sys perf sample '\\Processor(_Total)\\% Processor Time' --english --count 5\n";

pub fn query(args:&[String])->Result<CommandOutput>{
    if args.iter().any(|a|matches!(a.as_str(),"--help"|"-h"))||args.first().is_some_and(|a|a=="help"){return Ok(CommandOutput::ok(USAGE));}
    #[cfg(windows)] { native::query(args) }
    #[cfg(not(windows))] {let _=args;Ok(CommandOutput::error("sys perf requiere Windows",1))}
}
#[cfg(windows)]
mod native{
    use super::*;
    use anyhow::{Context,ensure,bail};
    use std::{ffi::c_void,fmt::Write,ptr::{null,null_mut},time::{Duration,Instant}};
    type Handle=*mut c_void;
    const MORE:u32=0x800007D2;
    const FORMAT:u32=0x00000200|0x00008000; // double, no artificial cap at 100
    #[repr(C)] struct Value { status:u32, data:f64 }
    #[repr(C)] struct Item { name:*mut u16, value:Value }
    #[link(name="pdh")]
    unsafe extern "system"{
        fn PdhEnumObjectsW(source:*const u16,machine:*const u16,objects:*mut u16,len:*mut u32,detail:u32,refresh:i32)->u32;
        fn PdhEnumObjectItemsW(source:*const u16,machine:*const u16,object:*const u16,counters:*mut u16,counter_len:*mut u32,instances:*mut u16,instance_len:*mut u32,detail:u32,flags:u32)->u32;
        fn PdhOpenQueryW(source:*const u16,user:usize,query:*mut Handle)->u32;
        fn PdhAddCounterW(query:Handle,path:*const u16,user:usize,counter:*mut Handle)->u32;
        fn PdhAddEnglishCounterW(query:Handle,path:*const u16,user:usize,counter:*mut Handle)->u32;
        fn PdhCollectQueryData(query:Handle)->u32;
        fn PdhGetFormattedCounterValue(counter:Handle,format:u32,kind:*mut u32,value:*mut Value)->u32;
        fn PdhGetFormattedCounterArrayW(counter:Handle,format:u32,bytes:*mut u32,count:*mut u32,items:*mut Item)->u32;
        fn PdhCloseQuery(query:Handle)->u32;
    }
    fn checked(code:u32,operation:&str)->Result<()>{
        ensure!(code==0,"{operation}: PDH 0x{code:08X}");Ok(())
    }
    fn wide(s:&str)->Result<Vec<u16>>{ensure!(!s.contains('\0'),"NUL inválido");Ok(s.encode_utf16().chain([0]).collect())}
    fn multistring(data:&[u16])->Vec<String>{data.split(|v|*v==0).take_while(|s|!s.is_empty()).map(String::from_utf16_lossy).collect()}
    fn size_guard(n:u32)->Result<usize>{ensure!(n<=16*1024*1024,"Tamaño PDH excesivo");Ok(n as usize)}
    fn objects()->Result<Vec<String>>{
        let mut len=0u32;
        let rc=unsafe{PdhEnumObjectsW(null(),null(),null_mut(),&mut len,400,1)};
        if rc!=MORE{checked(rc,"PdhEnumObjectsW")?;}
        for _ in 0..3{
            let mut buf=vec![0u16;size_guard(len)?];
            let rc=unsafe{PdhEnumObjectsW(null(),null(),buf.as_mut_ptr(),&mut len,400,0)};
            if rc==MORE{continue;}
            checked(rc,"PdhEnumObjectsW")?;return Ok(multistring(&buf));
        }
        bail!("La lista de objetos PDH cambió durante la consulta")
    }
    fn object_items(object:&str)->Result<(Vec<String>,Vec<String>)>{
        let w=wide(object)?;let(mut nc,mut ni)=(0,0);
        let rc=unsafe{PdhEnumObjectItemsW(null(),null(),w.as_ptr(),null_mut(),&mut nc,null_mut(),&mut ni,400,0)};
        if rc!=MORE{checked(rc,"PdhEnumObjectItemsW")?;}
        for _ in 0..3{
            let mut c=vec![0u16;size_guard(nc)?.max(1)];let mut i=vec![0u16;size_guard(ni)?.max(1)];
            let rc=unsafe{PdhEnumObjectItemsW(null(),null(),w.as_ptr(),c.as_mut_ptr(),&mut nc,i.as_mut_ptr(),&mut ni,400,0)};
            if rc==MORE{continue;}
            checked(rc,"PdhEnumObjectItemsW")?;return Ok((multistring(&c),multistring(&i)));
        }
        bail!("La lista de contadores PDH cambió durante la consulta")
    }
    struct Query(Handle);
    impl Drop for Query{fn drop(&mut self){unsafe{PdhCloseQuery(self.0);}}}
    #[derive(serde::Serialize)]
    struct Sample{sample:u32,elapsed_ms:u64,path:String,instance:Option<String>,value:Option<f64>,status:String}
    fn read_value(v:&Value)->(Option<f64>,String){if matches!(v.status,0|1)&&v.data.is_finite(){(Some(v.data),"OK".into())}else{(None,format!("0x{:08X}",v.status))}}
    fn sample_counter(h:Handle,path:&str,sample:u32,elapsed_ms:u64)->Result<Vec<Sample>>{
        let build=|instance:Option<String>,v:Option<f64>,status:String|Sample{sample,elapsed_ms,path:path.to_owned(),instance,value:v,status};
        if path.contains('*'){
            let(mut bytes,mut count)=(0,0);
            let rc=unsafe{PdhGetFormattedCounterArrayW(h,FORMAT,&mut bytes,&mut count,null_mut())};
            if rc!=MORE{
                if rc==0&&count==0{return Ok(vec![build(None,None,"Sin instancias".into())]);}
                return Ok(vec![build(None,None,format!("PDH 0x{rc:08X}"))]);
            }
            for _ in 0..3{
                let mut buffer=vec![0u64;size_guard(bytes)?.div_ceil(8)];
                let rc=unsafe{PdhGetFormattedCounterArrayW(h,FORMAT,&mut bytes,&mut count,buffer.as_mut_ptr().cast())};
                if rc==MORE{continue;}
                if rc!=0{return Ok(vec![build(None,None,format!("PDH 0x{rc:08X}"))]);}
                ensure!(count as usize<=buffer.len()*8/std::mem::size_of::<Item>(),"Matriz PDH inválida");
                let items=unsafe{std::slice::from_raw_parts(buffer.as_ptr().cast::<Item>(),count as usize)};
                let mut rows=Vec::new();
                let low=buffer.as_ptr() as usize;let high=low+buffer.len()*8;
                for item in items{
                    let p=item.name as usize;
                    let instance=if p>=low&&p<high&&(p-low)%2==0{
                        let raw=unsafe{std::slice::from_raw_parts(item.name,(high-p)/2)};
                        Some(String::from_utf16_lossy(&raw[..raw.iter().position(|v|*v==0).unwrap_or(raw.len())]))
                    }else{None};
                    let(v,status)=read_value(&item.value);rows.push(build(instance,v,status));
                }
                return Ok(rows);
            }
            return Ok(vec![build(None,None,"Instancias cambiaron durante lectura".into())]);
        }
        let mut v=Value{status:0,data:0.0};
        let rc=unsafe{PdhGetFormattedCounterValue(h,FORMAT,null_mut(),&mut v)};
        if rc!=0{return Ok(vec![build(None,None,format!("PDH 0x{rc:08X}"))]);}
        let(value,status)=read_value(&v);Ok(vec![build(None,value,status)])
    }
    fn output_list(title:&str,grouped:&[(&str,Vec<String>)],csv:bool,json:bool)->Result<CommandOutput>{
        let mut out=String::new();
        if json {writeln!(out,"{}",serde_json::to_string_pretty(&grouped.iter().map(|(k,v)|(*k,v)).collect::<std::collections::BTreeMap<_,_>>())?)?;}
        else if csv{out.push_str("category,name\n");for(k,values)in grouped{for v in values{writeln!(out,"{},{}",crate::support::csv::escape(k),crate::support::csv::escape(v))?;}}}
        else{writeln!(out,"{title}\nOrigen: Windows PDH")?;for(k,values)in grouped{writeln!(out,"\n{k}: {}",values.len())?;for v in values{writeln!(out,"  {v}")?;}}}
        Ok(CommandOutput::ok(out))
    }
    pub fn query(args:&[String])->Result<CommandOutput>{
        let mode=args.first().map(String::as_str).unwrap_or("objects");
        let (mut csv,mut json,mut english,mut count,mut interval)=(false,false,false,1u32,1000u64);
        let mut paths=Vec::new();let mut it=args.iter().skip(1);
        while let Some(a)=it.next(){match a.as_str(){
            "--csv" if !json=>csv=true,"--json" if !csv=>json=true,
            "--english" if mode=="sample"=>english=true,
            "--count" if mode=="sample"=>count=it.next().context("Falta --count")?.parse()?,
            "--interval" if mode=="sample"=>interval=it.next().context("Falta --interval")?.parse()?,
            v if !v.starts_with('-')=>paths.push(v.to_owned()),
            _=>return Ok(CommandOutput::error(USAGE,2)),
        }}
        match mode{
            "objects" if paths.is_empty()=>return output_list("OBJETOS DE RENDIMIENTO",&[("Objetos",objects()?)],csv,json),
            "counters" if paths.len()==1=>{let(c,i)=object_items(&paths[0])?;return output_list(&format!("CONTADORES — {}",paths[0]),&[("Contadores",c),("Instancias",i)],csv,json);},
            "sample" if !paths.is_empty()=>{},
            _=>return Ok(CommandOutput::error(USAGE,2)),
        }
        ensure!((1..=120).contains(&count)&&(250..=10000).contains(&interval)&&paths.len()<=64,"Límites: 1..120 muestras, 250..10000 ms, 64 rutas");
        let mut h=null_mut();checked(unsafe{PdhOpenQueryW(null(),0,&mut h)},"PdhOpenQueryW")?;let query=Query(h);
        let mut counters=Vec::new();
        for path in paths{
            let w=wide(&path)?;let mut h=null_mut();
            let rc=unsafe{if english{PdhAddEnglishCounterW(query.0,w.as_ptr(),0,&mut h)}else{PdhAddCounterW(query.0,w.as_ptr(),0,&mut h)}};
            checked(rc,&format!("PDH {path}"))?;counters.push((path,h));
        }
        checked(unsafe{PdhCollectQueryData(query.0)},"PdhCollectQueryData")?;
        let start=Instant::now();let mut rows=Vec::new();
        for n in 1..=count{
            std::thread::sleep(Duration::from_millis(interval));
            checked(unsafe{PdhCollectQueryData(query.0)},"PdhCollectQueryData")?;
            let elapsed=start.elapsed().as_millis() as u64;
            for(path,h)in &counters{rows.extend(sample_counter(*h,path,n,elapsed)?);}
        }
        let mut out=String::new();
        if json{writeln!(out,"{}",serde_json::to_string_pretty(&rows)?)?;}
        else if csv{
            out.push_str("sample,elapsed_ms,counter,instance,value,status\n");
            for r in &rows{writeln!(out,"{},{},{},{},{},{}",r.sample,r.elapsed_ms,crate::support::csv::escape(&r.path),crate::support::csv::escape(r.instance.as_deref().unwrap_or("")),r.value.map(|v|v.to_string()).unwrap_or_default(),r.status)?;}
        }else{
            writeln!(out,"RENDIMIENTO — PDH\nIntervalo: {interval} ms\nMuestras: {count}\nUnidad: según el contador de Windows\n")?;
            for r in &rows{writeln!(out,"Muestra: {} / {} ms\nContador: {}\nInstancia: {}\nValor: {}\nEstado: {}\n",r.sample,r.elapsed_ms,r.path,r.instance.as_deref().unwrap_or("—"),r.value.map(|v|format!("{v:.3}")).unwrap_or_else(||"No disponible".into()),r.status)?;}
        }
        let invalid=rows.iter().filter(|r|r.value.is_none()).count();
        Ok(CommandOutput{stdout:out,stderr:if invalid>0{format!("{invalid} valores PDH no disponibles\n")}else{String::new()},status:if invalid>0{1}else{0}})
    }
}
