use std::collections::HashSet;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::style::Style;
use ratatui::text::Line;

use crate::app::App;
use crate::app::screen::Screen;
use crate::category::TestFolders;
use crate::diff::FileContent;
use crate::github::PullRequest;
use crate::github::source::Source;
use crate::review::{ReviewState, Tab};
use crate::store::{Marks, Store};
use crate::test_support::{TempDir, config, file, file_with_hunks, group, hunk, pull_request};
use crate::verdict::Verdict;

use super::diff::visible_diff_lines;
use super::draw;

pub(super) struct Screenshot(pub(super) Buffer);

impl Screenshot {
    pub(super) fn rows(&self) -> Vec<String> {
        let area = self.0.area;
        (0..area.height)
            .map(|y| (0..area.width).map(|x| self.0[(x, y)].symbol()).collect())
            .collect()
    }

    pub(super) fn text(&self) -> String {
        self.rows().join("\n")
    }

    /// Style of the first cell of the first row that contains `text`.
    pub(super) fn style_of(&self, text: &str) -> Style {
        let rows = self.rows();
        let y = rows.iter().position(|row| row.contains(text)).expect(text);
        let byte = rows[y].find(text).unwrap();
        let column = rows[y][..byte].chars().count();
        self.0[(u16::try_from(column).unwrap(), u16::try_from(y).unwrap())].style()
    }
}

pub(super) fn draw_app(app: &App, width: u16, height: u16) -> Screenshot {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| draw(frame, app)).unwrap();
    Screenshot(terminal.backend().buffer().clone())
}

pub(super) fn app(dir: &TempDir, screen: Screen) -> App {
    let mut app = App::new(config(&[]), Store::new(dir.path().into()), true);
    app.screen = screen;
    app
}

/// The sample review as local changes with `src/a.rs` staged, with `change` applied to its PR
/// first.
pub(super) fn local_review(dir: &TempDir, change: impl FnOnce(&mut PullRequest)) -> App {
    let state = review_state_with(|pr| {
        pr.source = Source::Local("/repo".to_string());
        pr.staged = Some(HashSet::from(["src/a.rs".to_string()]));
        change(pr);
    });
    app(dir, Screen::Review(Box::new(state)))
}

pub(super) fn review_state() -> ReviewState {
    review_state_with(|_| {})
}

/// The sample review, with `change` applied to its PR first.
pub(super) fn review_state_with(change: impl FnOnce(&mut PullRequest)) -> ReviewState {
    let mut pr = pull_request(vec![
        file_with_hunks(
            "src/a.rs",
            vec![
                hunk("@@ -1 +1 @@ fn main()", &["-old", "+new", " same\tx"]),
                hunk("@@ -9 +9 @@", &["+second"]),
            ],
        ),
        file_with_hunks("src/b.rs", vec![hunk("@@ -1 +1 @@", &["+b"])]),
        file("logo.png", FileContent::Binary),
    ]);
    let verdicts = vec![
        vec![Verdict::Real, Verdict::NoOp],
        vec![Verdict::Unchecked("Ollama down".to_string())],
        Vec::new(),
    ];
    change(&mut pr);
    ReviewState::new(pr, verdicts, Marks::new(), &TestFolders::default())
}

/// The sample review with `src/a.rs` selected, below the root and its `src` folder.
pub(super) fn reviewing(dir: &TempDir) -> App {
    let mut state = review_state();
    state.selected = 2;
    app(dir, Screen::Review(Box::new(state)))
}

pub(super) fn state_mut(app: &mut App) -> &mut ReviewState {
    match &mut app.screen {
        Screen::Review(state) => state,
        _ => panic!("not reviewing"),
    }
}

pub(super) fn review_state_ref(app: &App) -> &ReviewState {
    match &app.screen {
        Screen::Review(state) => state,
        _ => panic!("not reviewing"),
    }
}

/// The sample review in two groups, with the first group selected.
pub(super) fn grouped(dir: &TempDir) -> App {
    let mut app = reviewing(dir);
    let state = state_mut(&mut app);
    state.show_groups(
        Tab::Changes,
        vec![
            group("Core logic", &["src/a.rs", "src/b.rs"]),
            group("Assets", &["logo.png"]),
        ],
    );
    state.selected = 0;
    app
}

/// The visible diff lines of the selection, without trailing spaces.
pub(super) fn diff_texts(app: &App, height: usize, width: usize) -> Vec<String> {
    let state = review_state_ref(app);
    texts(&visible_diff_lines(
        state,
        &state.diff_panes()[0],
        height,
        width,
    ))
}

pub(super) fn texts(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.to_string().trim_end().to_string())
        .collect()
}
