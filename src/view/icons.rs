use rune::Icon;

macro_rules! line_icon {
    ($name:ident, $body:literal) => {
        pub(super) static $name: Icon = Icon {
            name: concat!("gitdesk-", stringify!($name)),
            view: 16.0,
            body: concat!(
                r#"<g fill="none" stroke="currentColor" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round">"#,
                $body,
                "</g>",
            ),
        };
    };
}

line_icon!(
    BRANCH,
    r#"<path d="M4 5v6m0-2.5h3a4 4 0 0 0 4-4"/><circle cx="4" cy="3.5" r="1.5"/><circle cx="4" cy="12.5" r="1.5"/><circle cx="11" cy="3" r="1.5"/>"#
);
line_icon!(
    OVERVIEW,
    r#"<rect x="2" y="2.5" width="12" height="11" rx="1.5"/><path d="M2 6h12M6.5 6v7.5"/>"#
);
line_icon!(
    CHANGES,
    r#"<path d="M2.5 4h3l1.5-1.5h6.5v11h-11zM5.5 9h5m-2.5-2.5v5"/>"#
);
line_icon!(DIFF, r#"<path d="m5 5-3 3 3 3m6-6 3 3-3 3m-2-8-2 10"/>"#);
line_icon!(
    HISTORY,
    r#"<circle cx="8" cy="8" r="5.75"/><path d="M8 4.75V8l2.5 1.5"/>"#
);
line_icon!(STASH, r#"<path d="M3 6v7h10V6M2 3h12v3H2zM6.5 8.5h3"/>"#);
line_icon!(
    SETTINGS,
    r#"<path d="M2.5 4h7m3 0h1m-11 4h2m3 0h6m-11 4h6m3 0h2"/><circle cx="11" cy="4" r="1.5"/><circle cx="6" cy="8" r="1.5"/><circle cx="10" cy="12" r="1.5"/>"#
);
line_icon!(
    REMOTE,
    r#"<circle cx="8" cy="8" r="5.75"/><ellipse cx="8" cy="8" rx="2.5" ry="5.75"/><path d="M2.25 8h11.5"/>"#
);
line_icon!(
    TAG,
    r#"<path d="M2.5 3h5l6.5 6.5-4.5 4.5-7-7z"/><circle cx="5.25" cy="5.75" r=".6" fill="currentColor"/>"#
);
line_icon!(
    WORKTREES,
    r#"<rect x="5.5" y="2" width="5" height="4" rx=".7"/><rect x="2" y="10" width="4" height="4" rx=".7"/><rect x="10" y="10" width="4" height="4" rx=".7"/><path d="M8 6v2M4 10V8h8v2"/>"#
);
line_icon!(
    FETCH,
    r#"<path d="M8 2.5v7m-2.5-2.5L8 9.5 10.5 7M3 10v3.5h10V10"/>"#
);
line_icon!(PULL, r#"<path d="M8 2.5v11m-3.5-3.5L8 13.5l3.5-3.5"/>"#);
line_icon!(PUSH, r#"<path d="M8 13.5v-11M4.5 6 8 2.5 11.5 6"/>"#);
line_icon!(
    REFRESH,
    r#"<path d="M13.5 6a5.75 5.75 0 1 0 .2 3.5M13.5 2.5V6H10"/>"#
);
line_icon!(EXTERNAL, r#"<path d="M8 3H3v10h10V8m-4-5h4v4m0-4L7 9"/>"#);
line_icon!(
    TERMINAL,
    r#"<rect x="2" y="3" width="12" height="10" rx="1.5"/><path d="m4.5 6 2 2-2 2m4 0H11"/>"#
);
line_icon!(BACK, r#"<path d="M13 8H3m4-4L3 8l4 4"/>"#);
line_icon!(PLUS, r#"<path d="M8 4v8M4 8h8"/>"#);
line_icon!(MINUS, r#"<path d="M4 8h8"/>"#);
line_icon!(
    MORE,
    r#"<path d="M4 8h.1m3.85 0h.1m3.85 0h.1" stroke-width="2"/>"#
);
