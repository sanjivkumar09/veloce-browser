use windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT;

use crate::core::session::SessionSnapshot;
use crate::ui::chrome::ChromeLayout;

/// Returns `true` when a dragged tab cursor has moved far enough outside the
/// tab strip (horizontal or vertical sidebar) to detach into a new window.
pub fn is_drag_tear_off_point(layout: &ChromeLayout, x: i32, y: i32) -> bool {
    let pad = (40 * layout.dpi as i32 / 96).max(32);
    if layout.sidebar_width > 0 {
        x > layout.sidebar_width + pad || x < -pad || y < -pad || y > layout.height + pad
    } else {
        y > layout.tab_strip_height + pad || y < -pad || x < -pad || x > layout.width + pad
    }
}

/// Computes `(x, y, width, height)` for `CreateWindowExW` from a saved session's
/// `window_bounds`, falling back to `(CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820)`.
pub fn restore_window_bounds_from_session(session: &SessionSnapshot) -> (i32, i32, i32, i32) {
    if let Some([l, t, r, b]) = session.window_bounds {
        let w = r - l;
        let h = b - t;
        if w >= 400 && h >= 300 {
            return (l, t, w, h);
        }
    }
    (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820)
}

/// Returns JavaScript that toggles a distraction-free Reader Mode overlay on
/// the current webpage using Light or Dark theme colors.
pub fn reader_mode_script(dark: bool) -> String {
    let (bg, fg, muted, border) = if dark {
        ("#16181d", "#e7e9ee", "#9aa3b2", "#2b303b")
    } else {
        ("#fbfaf7", "#1f2328", "#656d76", "#e4e0d8")
    };
    format!(
        r#"(function(){{
  if(window.__veloceReaderActive){{
    window.__veloceReaderActive=false;
    if(window.__veloceOrigHtml!==undefined){{
      document.body.innerHTML=window.__veloceOrigHtml;
      if(window.__veloceOrigStyle!==null)document.body.setAttribute('style',window.__veloceOrigStyle);
      else document.body.removeAttribute('style');
    }}else{{location.reload();}}
    return;
  }}
  var src=document.querySelector('article,main,[role="main"]')||document.body;
  if(!src)return;
  var clone=src.cloneNode(true);
  clone.querySelectorAll('script,style,nav,aside,footer,header,iframe,[role="banner"],[role="navigation"]').forEach(function(n){{n.remove();}});
  window.__veloceOrigHtml=document.body.innerHTML;
  window.__veloceOrigStyle=document.body.getAttribute('style');
  window.__veloceReaderActive=true;
  var title=document.title||'Reader View';
  document.body.setAttribute('style','margin:0;padding:48px 24px;background:{bg};color:{fg};font-family:Georgia,"Segoe UI",serif;line-height:1.72;font-size:19px;');
  document.body.innerHTML='<div style="max-width:720px;margin:0 auto;">'
    +'<div style="display:flex;justify-content:space-between;align-items:center;padding-bottom:16px;margin-bottom:24px;border-bottom:1px solid {border};font-family:\'Segoe UI\',sans-serif;font-size:13px;color:{muted};">'
    +'<span>Veloce Reader Mode</span>'
    +'<button onclick="window.__veloceReaderActive=false;document.body.innerHTML=window.__veloceOrigHtml;if(window.__veloceOrigStyle!==null)document.body.setAttribute(\'style\',window.__veloceOrigStyle);else document.body.removeAttribute(\'style\');" style="padding:5px 12px;border-radius:6px;border:1px solid {border};background:transparent;color:{fg};cursor:pointer;">Exit Reader</button>'
    +'</div>'
    +'<h1 style="font-size:32px;line-height:1.25;margin:0 0 24px 0;">'+title.replace(/</g,'&lt;')+'</h1>'
    +'<div id="veloce-reader-body"></div></div>';
  document.getElementById('veloce-reader-body').appendChild(clone);
}})();"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_tear_off_horizontal_and_vertical() {
        let mut layout = ChromeLayout {
            dpi: 96,
            width: 1280,
            height: 820,
            tab_strip_height: 40,
            sidebar_width: 0,
            ..Default::default()
        };
        assert!(!is_drag_tear_off_point(&layout, 200, 20));
        assert!(!is_drag_tear_off_point(&layout, 200, 75));
        assert!(is_drag_tear_off_point(&layout, 200, 90));

        layout.sidebar_width = 240;
        assert!(!is_drag_tear_off_point(&layout, 120, 300));
        assert!(is_drag_tear_off_point(&layout, 300, 300));
    }

    #[test]
    fn session_window_bounds_fallback_and_restore() {
        let mut sess = SessionSnapshot::default();
        assert_eq!(
            restore_window_bounds_from_session(&sess),
            (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820)
        );
        sess.window_bounds = Some([100, 50, 1100, 750]);
        assert_eq!(
            restore_window_bounds_from_session(&sess),
            (100, 50, 1000, 700)
        );
        sess.window_bounds = Some([0, 0, 100, 100]);
        assert_eq!(
            restore_window_bounds_from_session(&sess),
            (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820)
        );
    }
}
