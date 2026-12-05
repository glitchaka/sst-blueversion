//! Isolated native SST editorial component laboratory. No host operations.
use std::sync::Mutex;

pub const COUNT: u8 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DemoState {
    pub page: u8,
    pub selected: u8,
    pub tick: u32,
    pub paused: bool,
    pub action: bool,
    pub palette_offset: usize,
}
impl DemoState {
    const CLOSED: Self = Self { page:0, selected:0, tick:0, paused:false, action:false, palette_offset:0 };
    fn new(page:u8) -> Self { Self {page, ..Self::CLOSED} }
    fn select_page(&mut self,page:u8) {
        let offset=self.palette_offset;
        *self=Self::new(page.clamp(1,COUNT));
        self.palette_offset=offset;
    }
    fn cycle_palette(&mut self,delta:i16) {
        let count=crate::core::palettes::PALETTES.len() as i16;
        self.palette_offset=(self.palette_offset as i16+delta).rem_euclid(count) as usize;
    }
    #[cfg(any(windows,test))]
    pub fn palette_name(self,active:&str)->&'static str {
        let palettes=crate::core::palettes::PALETTES;
        let base=palettes.iter().position(|p|p.name==active).unwrap_or(0);
        palettes[(base+self.palette_offset)%palettes.len()].name
    }
    fn step(&mut self,delta:i16) {
        self.select_page((i16::from(self.page)-1+delta).rem_euclid(i16::from(COUNT)) as u8+1);
    }
    fn focus(&mut self,delta:i16) {
        let count=6;
        self.selected=(i16::from(self.selected)+delta).rem_euclid(count) as u8;
        self.action=false;
    }
    fn advance(&mut self) { if !self.paused {self.tick=self.tick.wrapping_add(1);} }
    #[cfg(any(windows,test))]
    pub fn progress(self)->i32 { self.tick.saturating_mul(2).min(100) as i32 }
    #[cfg(any(windows,test))]
    pub fn cpu(self)->i32 {
        // 0..95: a deliberately repeating synthetic load rise and fall.
        let phase=(self.tick%100) as i32;
        15+if phase<50 {phase*8/5} else {(100-phase)*8/5}
    }
    #[cfg(windows)]
    pub fn blink(self)->bool { self.paused || (self.tick/5)%2==0 }
    #[cfg(windows)]
    pub fn phase(self)->i32 { (self.tick%12) as i32 }
}
static STATE: Mutex<DemoState> = Mutex::new(DemoState::CLOSED);
fn locked()->std::sync::MutexGuard<'static,DemoState> {
    STATE.lock().unwrap_or_else(|e|e.into_inner())
}
pub fn is_active()->bool {locked().page!=0}
#[cfg(windows)]
pub fn snapshot()->DemoState {*locked()}

pub struct Preview;
impl Preview {
    pub fn open()->anyhow::Result<Self>{
        let mut state=locked();
        anyhow::ensure!(state.page==0,"La demo ya está abierta.");
        state.select_page(1);
        Ok(Self)
    }
    pub fn show(&self,page:u8){locked().select_page(page);}
    pub fn step(&self,delta:i16){locked().step(delta);}
    pub fn focus(&self,delta:i16){locked().focus(delta);}
    pub fn cycle_palette(&self,delta:i16){locked().cycle_palette(delta);}
    pub fn pause(&self){let mut s=locked();s.paused=!s.paused;}
    pub fn action(&self){let mut s=locked();s.action=!s.action;}
    pub fn reset(&self){let mut s=locked();let page=s.page;s.select_page(page);}
    pub fn advance(&self){locked().advance();}
}
impl Drop for Preview {fn drop(&mut self){*locked()=DemoState::CLOSED;}}

#[cfg(windows)]
pub const TITLES: [&str;COUNT as usize]=[
    "Estructura y recortes",
    "Foco y controles",
    "Instrumentación",
    "Transferencia y señal",
    "Estados y evidencia",
    "Tipografía y navegación",
];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogue_has_native_geometry_and_36_isolated_specimens(){
        let source=include_str!("editorial_demo.slint");
        assert!(!source.contains("@image-url("));
        assert!(!source.contains("Image {"));
        for page in 1..=COUNT {
            let marker=format!("if root.page == {page} : Rectangle");
            assert_eq!(source.matches(&marker).count(),1,"family {page}");
        }
        assert_eq!(source.matches("// specimen ").count(),36);
        assert!(source.matches("Path {").count()+include_str!("graphic_kit.slint").matches("Path {").count()>=40);
        let kit=include_str!("graphic_kit.slint");
        let production=include_str!("gui_slint.rs");
        let imports=source.lines().next().unwrap().strip_prefix("import { ").unwrap()
            .split(" }").next().unwrap().split(", ").collect::<Vec<_>>();
        assert_eq!(imports.len(),36);
        for component in imports {
            assert!(kit.contains(&format!("export component {component} ")), "missing reusable definition {component}");
            assert!(source.contains(&format!("{component} {{")), "missing catalogue instance {component}");
        }
        // The catalogue now composes exported controls rather than drawing
        // primitive shapes directly. Verify the shared primitives transitively.
        for component in ["ActiveRecord","OptionSelector","DatumDivider","RadialTwenty","ThresholdScale"] {
            assert!(kit.contains(&format!("export component {component} ")));
            assert!(kit.contains(&format!("{component} {{")), "missing composed use {component}");
            assert!(production.contains(&format!("{component} {{")), "missing production use {component}");
        }
    }
    #[test]
    fn preview_palettes_wrap_without_resetting_focus_or_motion(){
        let mut s=DemoState::new(4);
        s.focus(1);s.advance();s.action=true;
        let initial=s;
        s.cycle_palette(1);
        assert_eq!(s.palette_name("gruvbox"),"sunset");
        assert_eq!((s.page,s.selected,s.tick,s.action),(initial.page,initial.selected,initial.tick,initial.action));
        s.step(1);assert_eq!(s.palette_name("gruvbox"),"sunset");
        s.cycle_palette(-2);assert_eq!(s.palette_name("gruvbox"),"mondongo");
        s.cycle_palette(1);assert_eq!(s.palette_name("golden"),"golden");
        assert_eq!(DemoState::CLOSED.palette_name("industrial"),"industrial");
    }
    #[test]
    fn navigation_wraps_and_resets_local_interaction(){
        let mut s=DemoState::new(1);
        s.step(-1);assert_eq!(s.page,COUNT);
        s.focus(1);s.advance();s.action=true;s.paused=true;
        s.step(1);assert_eq!(s,DemoState::new(1));
        s.select_page(200);assert_eq!(s.page,COUNT);
    }
    #[test]
    fn simulated_motion_is_bounded_and_pause_freezes(){
        let mut s=DemoState::new(4);
        assert_eq!(s.progress(),0);
        for _ in 0..50{s.advance();}
        assert_eq!(s.progress(),100);
        s.paused=true;s.advance();assert_eq!(s.tick,50);
        s.paused=false;
        let mut min=100;let mut max=0;
        for _ in 0..200{s.advance();min=min.min(s.cpu());max=max.max(s.cpu());assert_eq!(s.progress(),100);}
        assert!(min<25&&max>=85);
    }
    #[test]
    fn keyboard_focus_wraps_in_each_control(){
        let mut s=DemoState::new(2);s.focus(-1);assert_eq!(s.selected,5);
        s.focus(1);assert_eq!(s.selected,0);
        s.select_page(6);s.focus(-1);assert_eq!(s.selected,5);
    }
}
