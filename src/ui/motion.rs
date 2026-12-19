use std::collections::HashMap;
use std::time::Instant;

use crate::core::tab::TabId;
use crate::core::theme::MotionIntensity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Easing {
    Linear,
    EaseOutCubic,
    EaseInOutCubic,
}

impl Easing {
    pub fn eval(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseOutCubic => 1.0 - (1.0 - t).powi(3),
            Self::EaseInOutCubic => {
                if t < 0.5 {
                    4.0 * t * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(3) / 2.0
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Tween {
    pub from: f32,
    pub to: f32,
    pub start: Instant,
    pub duration_ms: f32,
    pub easing: Easing,
}

impl Tween {
    pub fn settled(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            duration_ms: 0.0,
            easing: Easing::EaseOutCubic,
        }
    }

    pub fn value_at(&self, now: Instant) -> f32 {
        if self.duration_ms <= 0.0 {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        if elapsed >= self.duration_ms {
            return self.to;
        }
        let p = self.easing.eval(elapsed / self.duration_ms);
        self.from + (self.to - self.from) * p
    }

    pub fn is_active(&self, now: Instant) -> bool {
        if self.duration_ms <= 0.0 || (self.from - self.to).abs() < 0.001 {
            return false;
        }
        let elapsed = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0;
        elapsed < self.duration_ms
    }

    pub fn retarget(
        &mut self,
        new_to: f32,
        base_duration_ms: f32,
        easing: Easing,
        now: Instant,
        scale: f32,
    ) {
        if (self.to - new_to).abs() < 0.001 && !self.is_active(now) {
            return;
        }
        let cur = self.value_at(now);
        self.from = cur;
        self.to = new_to;
        self.start = now;
        self.duration_ms = (base_duration_ms * scale).max(0.0);
        self.easing = easing;
    }
}

pub struct MotionState {
    pub hover_t: Tween,
    pub press_t: Tween,
    pub tab_hover_t: Tween,
    pub omnibox_focus_t: Tween,
    pub active_tab_x: Tween,
    pub active_tab_w: Tween,
    pub sidebar_w: Tween,
    pub ntp_entrance_t: Tween,
    pub ntp_hover_t: Tween,
    pub theme_t: Tween,
    pub tab_open_t: HashMap<TabId, Tween>,
    last_frame: Option<Instant>,
    pub last_frame_ms: f32,
}

impl MotionState {
    pub fn new(initial_sidebar_w: f32) -> Self {
        Self {
            hover_t: Tween::settled(0.0),
            press_t: Tween::settled(0.0),
            tab_hover_t: Tween::settled(0.0),
            omnibox_focus_t: Tween::settled(0.0),
            active_tab_x: Tween::settled(0.0),
            active_tab_w: Tween::settled(0.0),
            sidebar_w: Tween::settled(initial_sidebar_w),
            ntp_entrance_t: Tween::settled(1.0),
            ntp_hover_t: Tween::settled(0.0),
            theme_t: Tween::settled(1.0),
            tab_open_t: HashMap::new(),
            last_frame: None,
            last_frame_ms: 0.0,
        }
    }

    pub fn trigger_hover(&mut self, active: bool, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        self.hover_t.retarget(
            if active { 1.0 } else { 0.0 },
            110.0,
            Easing::EaseOutCubic,
            now,
            scale,
        );
    }

    pub fn trigger_press(&mut self, active: bool, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        self.press_t.retarget(
            if active { 1.0 } else { 0.0 },
            90.0,
            Easing::EaseOutCubic,
            now,
            scale,
        );
    }

    pub fn trigger_tab_hover(&mut self, active: bool, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        self.tab_hover_t.retarget(
            if active { 1.0 } else { 0.0 },
            120.0,
            Easing::EaseOutCubic,
            now,
            scale,
        );
    }

    pub fn trigger_omnibox_focus(
        &mut self,
        focused: bool,
        intensity: MotionIntensity,
        now: Instant,
    ) {
        let scale = intensity.duration_scale();
        self.omnibox_focus_t.retarget(
            if focused { 1.0 } else { 0.0 },
            180.0,
            Easing::EaseOutCubic,
            now,
            scale,
        );
    }

    pub fn trigger_active_tab_rect(
        &mut self,
        target_x: f32,
        target_w: f32,
        intensity: MotionIntensity,
        now: Instant,
    ) {
        let scale = intensity.duration_scale();
        if (self.active_tab_w.to - 0.0).abs() < 0.01 && !self.active_tab_w.is_active(now) {
            self.active_tab_x = Tween::settled(target_x);
            self.active_tab_w = Tween::settled(target_w);
        } else {
            self.active_tab_x
                .retarget(target_x, 150.0, Easing::EaseOutCubic, now, scale);
            self.active_tab_w
                .retarget(target_w, 150.0, Easing::EaseOutCubic, now, scale);
        }
    }

    #[allow(dead_code)]
    pub fn trigger_sidebar_width(
        &mut self,
        target_w: f32,
        intensity: MotionIntensity,
        now: Instant,
    ) {
        let scale = intensity.duration_scale();
        self.sidebar_w
            .retarget(target_w, 220.0, Easing::EaseInOutCubic, now, scale);
    }

    pub fn trigger_ntp_entrance(&mut self, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        if scale <= 0.0 {
            self.ntp_entrance_t = Tween::settled(1.0);
        } else {
            self.ntp_entrance_t = Tween {
                from: 0.0,
                to: 1.0,
                start: now,
                duration_ms: 420.0 * scale,
                easing: Easing::EaseOutCubic,
            };
        }
    }

    pub fn trigger_ntp_hover(&mut self, active: bool, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        self.ntp_hover_t.retarget(
            if active { 1.0 } else { 0.0 },
            130.0,
            Easing::EaseOutCubic,
            now,
            scale,
        );
    }

    #[allow(dead_code)]
    pub fn trigger_theme(&mut self, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        if scale <= 0.0 {
            self.theme_t = Tween::settled(1.0);
        } else {
            self.theme_t = Tween {
                from: 0.0,
                to: 1.0,
                start: now,
                duration_ms: 240.0 * scale,
                easing: Easing::EaseInOutCubic,
            };
        }
    }

    pub fn trigger_tab_open(&mut self, id: TabId, intensity: MotionIntensity, now: Instant) {
        let scale = intensity.duration_scale();
        if scale <= 0.0 {
            return;
        }
        self.tab_open_t.insert(
            id,
            Tween {
                from: 0.15,
                to: 1.0,
                start: now,
                duration_ms: 200.0 * scale,
                easing: Easing::EaseOutCubic,
            },
        );
    }

    pub fn tab_scale(&self, id: TabId, now: Instant) -> f32 {
        self.tab_open_t
            .get(&id)
            .map(|t| t.value_at(now))
            .unwrap_or(1.0)
    }

    pub fn record_frame_and_prune(&mut self, now: Instant) {
        if let Some(prev) = self.last_frame {
            self.last_frame_ms = now.saturating_duration_since(prev).as_secs_f32() * 1000.0;
        }
        self.last_frame = Some(now);
        self.tab_open_t.retain(|_, t| t.is_active(now));
        if !self.has_active(now) {
            self.last_frame = None;
        }
    }

    pub fn has_active(&self, now: Instant) -> bool {
        self.hover_t.is_active(now)
            || self.press_t.is_active(now)
            || self.tab_hover_t.is_active(now)
            || self.omnibox_focus_t.is_active(now)
            || self.active_tab_x.is_active(now)
            || self.active_tab_w.is_active(now)
            || self.sidebar_w.is_active(now)
            || self.ntp_entrance_t.is_active(now)
            || self.ntp_hover_t.is_active(now)
            || self.theme_t.is_active(now)
            || self.tab_open_t.values().any(|t| t.is_active(now))
    }
}
