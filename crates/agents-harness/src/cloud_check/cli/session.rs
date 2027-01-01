//! `harness cloud-check session`: keeps, shows or forgets the id of the cloud session on this machine.

use crate::clone_place::here;
use crate::cloud_check::core::lines::session_id;
use crate::cloud_check::io::store::Store;
use crate::message::io::dirs;
use crate::msg;
use crate::worker_clone::Place;

/// The store of this repository, in the Organizer's clone only.
pub(super) fn store() -> Result<Store, String> {
    let dirs = dirs::current()?;
    let here = here();
    if here.place != Place::Organizer {
        return Err(msg!(
            "cloud_check.not_organizer",
            "harness cloud-check の request・session・wait は Organizer の clone で実行する。ここは {clone}",
            clone = here.name
        ));
    }
    Ok(Store::of(&dirs, &here.repo))
}

pub fn session(given: Option<&str>, forget: bool) -> i32 {
    match run(given, forget) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(why) => {
            eprintln!("{why}");
            1
        }
    }
}

fn run(given: Option<&str>, forget: bool) -> Result<String, String> {
    let store = store()?;
    if forget {
        store.forget_session()?;
        return Ok(msg!(
            "cloud_check.session_forgotten",
            "クラウドのセッションの記録を消した"
        ));
    }
    let Some(given) = given else {
        return Ok(store
            .session()
            .unwrap_or_else(|| msg!("cloud_check.session_none", "クラウドのセッションは記録されていない")));
    };
    let id = session_id(given).ok_or_else(|| {
        msg!(
            "cloud_check.session_form",
            "セッションの id（session_…）か、View の行のアドレスを指定する"
        )
    })?;
    store.set_session(&id)?;
    Ok(msg!(
        "cloud_check.session_kept",
        "クラウドのセッションを、このマシンに記録した"
    ))
}
