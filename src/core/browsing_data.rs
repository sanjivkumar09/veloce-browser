#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum ClearTimeRange {
    LastHour,
    Last24Hours,
    Last7Days,
    AllTime,
}

impl ClearTimeRange {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::LastHour => "Last Hour",
            Self::Last24Hours => "Last 24 Hours",
            Self::Last7Days => "Last 7 Days",
            Self::AllTime => "All Time",
        }
    }

    pub fn cutoff_epoch_s(self, now_s: i64) -> i64 {
        match self {
            Self::LastHour => now_s.saturating_sub(3_600),
            Self::Last24Hours => now_s.saturating_sub(86_400),
            Self::Last7Days => now_s.saturating_sub(7 * 86_400),
            Self::AllTime => 0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct BrowsingDataSelection {
    pub history: bool,
    pub cookies: bool,
    pub cache: bool,
    pub site_storage: bool,
    pub downloads: bool,
    pub autofill: bool,
    pub passwords: bool,
}

impl Default for BrowsingDataSelection {
    fn default() -> Self {
        Self {
            history: true,
            cookies: true,
            cache: true,
            site_storage: true,
            downloads: false,
            autofill: false,
            passwords: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    History,
    Cookies,
    Cache,
    SiteStorage,
}

impl BrowsingDataSelection {
    pub fn value_mut(&mut self, kind: DataKind) -> &mut bool {
        match kind {
            DataKind::History => &mut self.history,
            DataKind::Cookies => &mut self.cookies,
            DataKind::Cache => &mut self.cache,
            DataKind::SiteStorage => &mut self.site_storage,
        }
    }
}
