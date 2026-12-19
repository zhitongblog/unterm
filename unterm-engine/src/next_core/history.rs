use super::cell::ScreenCell;
use std::collections::VecDeque;

/// What a scrollback push cost, and what it gave back.
#[derive(Default)]
pub(super) struct ScrollbackPush {
    /// Rows that fell off the top, so prompt-row bookkeeping can follow them.
    pub(super) trimmed: usize,
    /// The last evicted row's buffer, emptied and ready to be filled again.
    pub(super) recycled: Option<Vec<ScreenCell>>,
}

#[derive(Default)]
pub(super) struct HistoryBuffer {
    /// A deque, not a `Vec`, because a full scrollback loses its oldest line
    /// for every new one.
    ///
    /// Dropping the front of a `Vec` shifts everything behind it: at the
    /// default 10,000-line limit that was a ~240 KB memmove per line of
    /// output, paid on every line forever once the buffer filled. It was 83%
    /// of the PTY reader thread on a flood, and -- worse -- it meant a
    /// terminal got permanently slower the longer a session ran. Both ends of
    /// a deque are O(1).
    scrollback: VecDeque<Vec<ScreenCell>>,
    viewport_top: Option<usize>,
    /// Row buffers an application's `CSI 3 J` gave back, handed out again as
    /// the repaint that follows pushes the same transcript into history.
    ///
    /// Claude Code clears and reprints its whole transcript many times a
    /// second while it streams. Freeing every row on the clear and allocating
    /// every row again on the reprint was a third of a repaint's cost
    /// (3,000 lines: 7.8 ms against 5.7 ms for the same bytes appended).
    spare: Vec<Vec<ScreenCell>>,
    /// The rows a `CSI 3 J` took away from under a reader who had scrolled
    /// back, shown in place of the ones the repaint has not written again yet.
    ///
    /// The repaint after the clear is not one write: a long transcript
    /// arrives in many pieces, and every frame drawn in between has less
    /// history than the reader's row. Clamped to what there was, the reader
    /// saw the screen jump to whatever row happened to be the bottom at that
    /// instant, many times a second -- and a wheel notch in one of those
    /// instants clamped the position itself, dropping them at the tail. With
    /// these rows the view is the new history as far as it has got and the old
    /// one from there on: the same transcript either way, so it holds still.
    ///
    /// Index-aligned with `scrollback`. A slot is emptied once the repaint has
    /// written its row again, its buffer going to the row that replaced it.
    /// Gone once the repaint has caught up, or once nobody is scrolled back.
    held: VecDeque<Vec<ScreenCell>>,
}

/// The most rows `spare` keeps. A repaint uses them up at once; the cap only
/// matters for an application that clears and then never prints again.
const SPARE_ROWS: usize = 4096;

impl HistoryBuffer {
    pub(super) fn scrollback_rows(&self) -> usize {
        self.scrollback.len()
    }

    pub(super) fn viewport_is_pinned(&self) -> bool {
        self.viewport_top.is_some()
    }

    pub(super) fn clear(&mut self) {
        self.scrollback.clear();
        self.spare = Vec::new();
        self.held.clear();
        self.viewport_top = None;
    }

    /// Whether `held` is standing in for rows the repaint has not reached.
    pub(super) fn holding(&self) -> bool {
        self.held.len() > self.scrollback.len()
    }

    /// Where the live lines start in the history the viewport sees.
    pub(super) fn live_start(&self) -> usize {
        if self.holding() {
            self.held.len()
        } else {
            self.scrollback.len()
        }
    }

    /// Row `index` of the history the viewport sees.
    fn view_row<'a>(
        &'a self,
        live_lines: &'a [Vec<ScreenCell>],
        index: usize,
    ) -> Option<&'a Vec<ScreenCell>> {
        if index < self.scrollback.len() {
            self.scrollback.get(index)
        } else if self.holding() && index < self.held.len() {
            self.held.get(index)
        } else {
            live_lines.get(index - self.live_start())
        }
    }

    fn release_hold(&mut self) {
        self.held.clear();
    }

    /// Following the tail again: nobody needs the old rows.
    fn unpinned(&mut self) {
        if self.viewport_top.is_none() {
            self.release_hold();
        }
    }

    /// Drop the scrollback because the *application* asked (`CSI 3 J`), and
    /// leave a reader who scrolled back where they were.
    ///
    /// TUIs built on Ink (Claude Code among them) repaint a frame taller than
    /// the screen as `CSI 2 J CSI 3 J CSI H` and then print the whole
    /// transcript again, many times a second while output streams. Resetting
    /// the viewport on each of those yanked anyone reading back up to the
    /// bottom. The row number is kept as it was: the repaint refills history
    /// with largely the same lines, so the same number lands on the same text,
    /// and `viewport_start` clamps it to the bottom until there is that much
    /// history again; until then `held` shows the old rows in their place.
    pub(super) fn clear_keeping_viewport(&mut self) {
        if self.viewport_top.is_some() {
            // A repaint cut short by the next one: the rows it did write fill
            // the slots it emptied, and the rest of the old ones stay.
            let rewritten = self.scrollback.len();
            if self.held.len() < rewritten {
                self.held = std::mem::take(&mut self.scrollback);
            } else {
                for (slot, row) in self.held.iter_mut().zip(self.scrollback.drain(..)) {
                    *slot = row;
                }
            }
            return;
        }
        self.release_hold();
        let room = SPARE_ROWS.saturating_sub(self.spare.len());
        let kept = self.scrollback.len().min(room);
        self.spare.extend(self.scrollback.drain(..kept));
        self.scrollback.clear();
    }

    /// Push a row into the scrollback, and hand back a row buffer to reuse.
    ///
    /// A full scrollback evicts a row for every row it takes -- at the very
    /// moment the caller needs a blank row for the bottom of the screen. So
    /// give it the evicted one. In steady state a scrolling terminal then
    /// allocates no rows at all, and the recycled buffer already holds a
    /// screen's worth of cells, so filling it does not climb back up through
    /// half a dozen reallocations.
    pub(super) fn push_scrollback(
        &mut self,
        line: Vec<ScreenCell>,
        max_lines: usize,
    ) -> ScrollbackPush {
        self.scrollback.push_back(line);
        let mut push = ScrollbackPush::default();
        while self.scrollback.len() > max_lines {
            push.recycled = self.evict_oldest();
            push.trimmed += 1;
        }
        if !self.held.is_empty() {
            // The repaint has written this row again: its old one is no longer
            // shown, and its buffer is the one to fill next.
            let index = self.scrollback.len() - 1;
            if push.recycled.is_none() {
                push.recycled = self.held.get_mut(index).map(std::mem::take);
            }
            if !self.holding() {
                self.release_hold();
            }
        }
        if push.recycled.is_none() {
            push.recycled = self.spare.pop();
        }
        push
    }

    fn evict_oldest(&mut self) -> Option<Vec<ScreenCell>> {
        let oldest = self.scrollback.pop_front()?;
        self.held.pop_front();
        if let Some(top) = self.viewport_top.as_mut() {
            *top = top.saturating_sub(1);
        }
        Some(oldest)
    }

    pub(super) fn extend_scrollback(
        &mut self,
        lines: impl IntoIterator<Item = Vec<ScreenCell>>,
        max_lines: usize,
    ) -> usize {
        self.scrollback.extend(lines);
        let trimmed = self.trim_overflow(max_lines);
        if !self.holding() {
            self.release_hold();
        }
        trimmed
    }

    /// Taken for a reflow or a screen switch, which renumber every row: the
    /// old rows held for a repaint would no longer line up, so they go.
    pub(super) fn take_scrollback(&mut self) -> VecDeque<Vec<ScreenCell>> {
        self.release_hold();
        std::mem::take(&mut self.scrollback)
    }

    pub(super) fn replace_scrollback(&mut self, scrollback: VecDeque<Vec<ScreenCell>>) {
        self.scrollback = scrollback;
    }

    pub(super) fn take_viewport_top(&mut self) -> Option<usize> {
        self.viewport_top.take()
    }

    pub(super) fn replace_viewport_top(&mut self, viewport_top: Option<usize>) {
        self.viewport_top = viewport_top;
    }

    pub(super) fn history_len(&self, live_lines: usize) -> usize {
        self.live_start() + live_lines
    }

    pub(super) fn viewport_start(&self, rows: usize, live_lines: usize) -> usize {
        let bottom = self.history_len(live_lines).saturating_sub(rows);
        self.viewport_top
            .map(|top| top.min(bottom))
            .unwrap_or(bottom)
    }

    pub(super) fn set_viewport_top_near(&mut self, target: isize, rows: usize, live_lines: usize) {
        let max_top = self.history_len(live_lines).saturating_sub(rows);
        let target = target.max(0) as usize;
        self.viewport_top = if target >= max_top {
            None
        } else {
            Some(target.saturating_sub(rows / 4).min(max_top))
        };
        self.unpinned();
    }

    /// Move the viewport by `delta` rows, clamped to the scrollback.
    ///
    /// Distinct from `set_viewport_top_near`, which snaps *near* an absolute
    /// target: wheel scrolling needs exact stepping, or every notch drifts.
    /// Reaching the bottom returns to `None` — following the live tail — so a
    /// scrolled-back viewport resumes tracking output instead of freezing one
    /// row short.
    pub(super) fn scroll_viewport_by(&mut self, delta: isize, rows: usize, live_lines: usize) {
        let max_top = self.history_len(live_lines).saturating_sub(rows);
        let current = self.viewport_top.unwrap_or(max_top) as isize;
        let next = (current + delta).clamp(0, max_top as isize) as usize;
        self.viewport_top = if next >= max_top { None } else { Some(next) };
        self.unpinned();
    }

    pub(super) fn history_range<'a>(
        &'a self,
        live_lines: &'a [Vec<ScreenCell>],
        start: usize,
        count: usize,
    ) -> Vec<&'a Vec<ScreenCell>> {
        let end = start
            .saturating_add(count)
            .min(self.history_len(live_lines.len()));
        (start..end)
            .filter_map(|idx| self.view_row(live_lines, idx))
            .collect()
    }

    pub(super) fn history_line<'a>(
        &'a self,
        live_lines: &'a [Vec<ScreenCell>],
        index: usize,
    ) -> Option<&'a Vec<ScreenCell>> {
        self.view_row(live_lines, index)
    }

    pub(super) fn scrollback(&self) -> &VecDeque<Vec<ScreenCell>> {
        &self.scrollback
    }

    fn trim_overflow(&mut self, max_lines: usize) -> usize {
        if self.scrollback.len() <= max_lines {
            return 0;
        }

        let overflow = self.scrollback.len() - max_lines;
        self.scrollback.drain(..overflow);
        let held = overflow.min(self.held.len());
        self.held.drain(..held);
        // A prefix drain on a deque moves the head, not the elements behind
        // it -- the whole reason this type changed.
        if let Some(top) = self.viewport_top.as_mut() {
            *top = top.saturating_sub(overflow);
        }
        overflow
    }
}
