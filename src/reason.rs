//! Why something with a friend didn't work, as a small closed list. The page turns each code into one sentence. Raw
//! error text never leaves the program, and a friend learns only what `to_friend` lets through.
use iroh::endpoint::{Connection, ConnectionError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    NotTrustedByMe,
    NotTrustedByFriend,
    Offline,
    RelayUnreachable,
    DifferentConnection,
    ClockOff,
    SessionOpen,
    BadText,
    Paused,
    Unpaired,
    FriendOutdated,
    Timeout,
    /// The invite comes from someone who is a friend here already.
    AlreadyFriends,
    /// The invite comes from a PC that the owner unpaired.
    Blocked,
    /// The code is damaged, too old, or not from a friend.
    BadCode,
    Unknown,
}
use Reason::*;
impl Reason {
    pub fn code(self) -> &'static str {
        match self {
            NotTrustedByMe => "not_trusted_by_me",
            NotTrustedByFriend => "not_trusted_by_friend",
            Offline => "offline",
            RelayUnreachable => "relay_unreachable",
            DifferentConnection => "different_connection",
            ClockOff => "clock_off",
            SessionOpen => "session_open",
            BadText => "bad_text",
            Paused => "paused",
            Unpaired => "unpaired",
            FriendOutdated => "friend_outdated",
            Timeout => "timeout",
            AlreadyFriends => "already_friends",
            Blocked => "blocked",
            BadCode => "bad_code",
            Unknown => "unknown",
        }
    }
    /// The number a paired friend sees when this PC refuses. Anything that isn't theirs to know is `Unknown`.
    /// Never 0: that is what a stranger gets, whatever the cause.
    pub(crate) fn to_friend(self) -> u32 {
        match self {
            NotTrustedByMe => 1,
            ClockOff => 2,
            SessionOpen => 3,
            BadText => 4,
            Paused => 5,
            _ => 15,
        }
    }
    fn from_friend(n: u64) -> Self {
        match n {
            1 => NotTrustedByFriend,
            2 => ClockOff,
            3 => SessionOpen,
            4 => BadText,
            5 => Paused,
            _ => Unknown,
        }
    }
    /// It may work by itself in a while, so an invitation keeps waiting.
    pub(crate) fn passing(self) -> bool {
        matches!(self, Offline | RelayUnreachable | Timeout)
    }
    /// The owner can answer the same invitation again after doing something about this.
    pub(crate) fn keeps_invitation(self) -> bool {
        !matches!(self, Unknown | FriendOutdated | Unpaired | SessionOpen)
    }
}
impl std::fmt::Display for Reason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            DifferentConnection => crate::wire::UNREACHABLE,
            r => r.code(),
        })
    }
}
impl std::error::Error for Reason {}

/// The code for any error. What has no reason of its own is "unknown".
pub fn code(e: &anyhow::Error) -> &'static str {
    of(e).code()
}
pub(crate) fn of(e: &anyhow::Error) -> Reason {
    e.downcast_ref::<Reason>().copied().unwrap_or(Unknown)
}
/// What the friend's end of a connection said by closing it. None while it is open, or when this end closed it.
pub(crate) enum Goodbye {
    Said(Reason),
    /// No word: a stranger's answer, a version before 0.7.1, or a program that is just quitting.
    Silent,
    /// The connection broke.
    Lost,
}
pub(crate) fn goodbye(c: &Connection) -> Option<Goodbye> {
    match c.close_reason()? {
        ConnectionError::ApplicationClosed(a) => {
            // Said this way since 0.6, also to older friends.
            if a.reason.ends_with(b"paused") {
                return Some(Goodbye::Said(Paused));
            }
            Some(match a.error_code.into_inner() {
                0 => Goodbye::Silent,
                n => Goodbye::Said(Reason::from_friend(n)),
            })
        }
        ConnectionError::LocallyClosed => None,
        _ => Some(Goodbye::Lost),
    }
}
