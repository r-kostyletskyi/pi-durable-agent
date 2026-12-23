//! How wide the conversation's column is (web's `lib/width.ts`): the transcript's text and the composer
//! stay this wide in a wide window, or take all of it.

use rune::El;

use crate::theme::{CHAT_WIDTH, CHAT_WIDTH_WIDE};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Width {
    #[default]
    Comfortable,
    Wide,
    Full,
}

impl Width {
    pub const ALL: [Self; 3] = [Self::Comfortable, Self::Wide, Self::Full];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Comfortable => "comfortable",
            Self::Wide => "wide",
            Self::Full => "full",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|width| width.name() == name)
    }

    /// The text's width, web's `--chat-width`; `None` is the whole window.
    pub const fn column(self) -> Option<f32> {
        match self {
            Self::Comfortable => Some(CHAT_WIDTH),
            Self::Wide => Some(CHAT_WIDTH_WIDE),
            Self::Full => None,
        }
    }

    /// `column` held to the width, with the 16 points of padding the text keeps on each side.
    pub fn cap(self, column: El) -> El {
        match self.column() {
            Some(width) => column.max_w(width + 32.0),
            None => column,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_is_web_s_46rem_72rem_or_all_of_the_window_and_unknown_names_are_none() {
        assert_eq!(Width::default().column(), Some(736.0));
        assert_eq!(Width::Wide.column(), Some(1152.0));
        assert_eq!(Width::Full.column(), None);
        for width in Width::ALL {
            assert_eq!(Width::from_name(width.name()), Some(width));
        }
        assert_eq!(Width::from_name("huge"), None);
    }
}
