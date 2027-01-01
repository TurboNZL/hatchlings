use std::path::PathBuf;

#[derive(Default)]
pub struct Queue {
    tracks: Vec<PathBuf>,
    index: Option<usize>,
}

impl Queue {
    pub fn tracks(&self) -> &[PathBuf] {
        &self.tracks
    }

    pub fn index(&self) -> Option<usize> {
        self.index
    }

    pub fn current(&self) -> Option<&PathBuf> {
        self.index.map(|i| &self.tracks[i])
    }

    /// Appends files. Returns the track to start if nothing was selected yet.
    pub fn add(&mut self, files: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
        self.tracks.extend(files);
        match self.index {
            None => self.select(0),
            Some(_) => None,
        }
    }

    pub fn select(&mut self, i: usize) -> Option<PathBuf> {
        let path = self.tracks.get(i)?.clone();
        self.index = Some(i);
        Some(path)
    }

    /// `None` at the end of the queue.
    pub fn next(&mut self) -> Option<PathBuf> {
        self.select(self.index? + 1)
    }

    /// Stays on the first track rather than wrapping.
    pub fn previous(&mut self) -> Option<PathBuf> {
        self.select(self.index?.saturating_sub(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_the_queue() {
        let mut q = Queue::default();
        assert_eq!(q.next(), None);
        assert_eq!(q.add(["a".into(), "b".into()]), Some("a".into()));
        assert_eq!(q.add(["c".into()]), None);
        assert_eq!(q.previous(), Some("a".into()));
        assert_eq!(q.next(), Some("b".into()));
        assert_eq!(q.next(), Some("c".into()));
        assert_eq!(q.next(), None);
        assert_eq!(q.index(), Some(2));
    }
}
