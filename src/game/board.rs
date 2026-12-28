//! Go rules and connected chains; shared by replay and board overlays.
use super::{Color, Move, Point};
use crate::Result;
/// Positions since the last setup edit, for ko and superko. Walking a tree depth
/// first keeps one history and rewinds it at each fork instead of copying it.
#[derive(Default)]
pub(super) struct BoardHistory {
    positions: Vec<(Vec<Option<Color>>, Color)>,
    start: usize,
}
#[derive(Clone, Copy)]
pub(super) struct Mark {
    start: usize,
    end: usize,
}
impl BoardHistory {
    pub fn record(&mut self, board: &Board) {
        self.positions.push((board.cells.clone(), board.next));
    }
    /// A setup edit ends the reach of earlier positions, which other forks may still need.
    pub fn restart(&mut self, board: &Board) {
        self.start = self.positions.len();
        self.record(board);
    }
    pub fn mark(&self) -> Mark {
        Mark {
            start: self.start,
            end: self.positions.len(),
        }
    }
    pub fn rewind(&mut self, mark: Mark) {
        self.start = mark.start;
        self.positions.truncate(mark.end);
    }
    fn reachable(&self) -> &[(Vec<Option<Color>>, Color)] {
        &self.positions[self.start..]
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub size: usize,
    pub cells: Vec<Option<Color>>,
    pub next: Color,
    pub move_number: usize,
    pub captures: [usize; 2],
}
impl Board {
    pub fn stone(&self, point: Point) -> Option<Color> {
        if point.x >= self.size || point.y >= self.size {
            return None;
        }
        self.cells[point.y * self.size + point.x]
    }
    /// Black's area lead when both players accept all remaining stones as alive.
    pub fn area_lead(&self, komi: f64) -> f64 {
        let mut area = [0; 2];
        let mut seen = vec![false; self.cells.len()];
        for (i, cell) in self.cells.iter().enumerate() {
            if let Some(color) = cell {
                area[color.index()] += 1;
            } else if !seen[i] {
                let mut borders = [false; 2];
                let mut points = 0;
                let mut open = vec![i];
                seen[i] = true;
                while let Some(empty) = open.pop() {
                    points += 1;
                    for adjacent in self.neighbors(empty) {
                        if let Some(color) = self.cells[adjacent] {
                            borders[color.index()] = true;
                        } else if !seen[adjacent] {
                            seen[adjacent] = true;
                            open.push(adjacent);
                        }
                    }
                }
                match borders {
                    [true, false] => area[0] += points,
                    [false, true] => area[1] += points,
                    _ => {}
                }
            }
        }
        f64::from(area[0] - area[1]) - komi
    }

    fn neighbors(&self, index: usize) -> impl Iterator<Item = usize> + use<> {
        let size = self.size;
        let (x, y) = (index % size, index / size);
        [
            (x > 0).then(|| index - 1),
            (x + 1 < size).then(|| index + 1),
            (y > 0).then(|| index - size),
            (y + 1 < size).then(|| index + size),
        ]
        .into_iter()
        .flatten()
    }
    pub(crate) fn group(&self, start: usize) -> (Vec<usize>, bool) {
        let color = self.cells[start];
        let mut seen = vec![false; self.cells.len()];
        seen[start] = true;
        let mut group = vec![start];
        let mut visited = 0;
        let mut liberty = false;
        while let Some(&index) = group.get(visited) {
            visited += 1;
            for neighbor in self.neighbors(index) {
                if self.cells[neighbor].is_none() {
                    liberty = true;
                } else if self.cells[neighbor] == color && !seen[neighbor] {
                    seen[neighbor] = true;
                    group.push(neighbor);
                }
            }
        }
        (group, liberty)
    }
    pub(super) fn apply(
        &mut self,
        played: Move,
        rules: &str,
        history: &BoardHistory,
    ) -> Result<()> {
        if let Some(point) = played.point {
            if point.x >= self.size || point.y >= self.size {
                return Err("Move is outside the board".into());
            }
            let index = point.y * self.size + point.x;
            if self.cells[index].is_some() {
                return Err("That intersection is occupied".into());
            }
            self.cells[index] = Some(played.color);
            for neighbor in self.neighbors(index) {
                if self.cells[neighbor] == Some(played.color.other()) {
                    let (group, liberty) = self.group(neighbor);
                    if !liberty {
                        self.captures[played.color.index()] += group.len();
                        for stone in group {
                            self.cells[stone] = None;
                        }
                    }
                }
            }
            let (own, liberty) = self.group(index);
            if !liberty {
                if rules != "new-zealand" || own.len() == 1 {
                    return Err("Suicide is illegal under these rules".into());
                }
                self.captures[played.color.other().index()] += own.len();
                for stone in own {
                    self.cells[stone] = None;
                }
            }
            let history = history.reachable();
            let repeated = if matches!(rules, "japanese" | "korean") {
                history.len() >= 2 && history[history.len() - 2].0 == self.cells
            } else {
                history.iter().any(|(cells, next)| {
                    *cells == self.cells
                        && (!matches!(rules, "aga" | "new-zealand")
                            || *next == played.color.other())
                })
            };
            if repeated {
                return Err("Ko or superko forbids this recapture".into());
            }
        }
        self.next = played.color.other();
        self.move_number += 1;
        Ok(())
    }
}
