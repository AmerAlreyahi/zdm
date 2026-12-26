//! What every kind of server has to do for a sync.
use std::path::Path;
use std::sync::Arc;

use zdm_servers::sync::{Act, Node, Rules, Stamp, Wanted, compare, here, there};
use zdm_servers::{Address, Problem, Shelf, Way};

/// Brings a whole folder here, finds it the same afterwards, and deletes `gone` there.
pub async fn down_and_same(shelf: &Shelf, to: &Address, folder: &str, dir: &Path, gone: &str) {
    let look = |folder: String| shelf.clone().look(to.clone(), Some(folder));
    let root = shelf.clone().root(to.clone(), folder.into()).await.unwrap();
    let on_server = there(root.clone(), true, look).await.unwrap();
    std::fs::create_dir_all(dir).unwrap();
    let rules = Rules { up: false, delete: true, by_size: false, dated: false };
    let (all, same) = compare(&on_server, &here(dir, true).unwrap(), rules);
    assert!(same == 0 && !all.is_empty() && all.iter().all(|c| c.act == Act::Send), "{all:?}");
    for change in &all {
        let wanted = Wanted {
            path: format!("{}/{}", root.trim_end_matches('/'), change.path),
            root: dir.into(),
            inside: change.path.clone(),
            from: change.from.unwrap(),
            to: None,
        };
        shelf.clone().fetch(to.clone(), wanted.clone(), Arc::default()).await.unwrap();
        // Now something is there that ZDM hasn't seen.
        let again = shelf.clone().fetch(to.clone(), wanted, Arc::default()).await;
        assert!(matches!(again, Err(Problem::Here(_))), "{again:?}");
    }
    let (left, same) = compare(&on_server, &here(dir, true).unwrap(), rules);
    assert!(left.is_empty() && same == all.len(), "{left:?}");

    let Some(Node::File(seen)) = on_server.nodes.get(gone).copied() else { panic!("{gone}") };
    let delete = |seen: Stamp| {
        shelf.clone().delete_seen(to.clone(), root.clone(), vec![(gone.into(), seen)], Arc::<Way>::default())
    };
    let other = delete(Stamp { size: seen.size + 1, ..seen }).await;
    assert!(matches!(other, Err(Problem::Other(_))), "one that changed stays: {other:?}");
    let still = there(root.clone(), true, look).await.unwrap();
    assert!(still.nodes.contains_key(gone));
    // The same when one is replaced: only the very file that was seen, and none unseen.
    let file = dir.canonicalize().unwrap().join(gone);
    let path = format!("{}/{gone}", root.trim_end_matches('/'));
    let put = |seen: Option<Stamp>| {
        let (shelf, to, file, path) = (shelf.clone(), to.clone(), file.clone(), path.clone());
        async move { shelf.upload_seen(to, &file, &path, seen, &Arc::default()).await }
    };
    assert!(matches!(put(Some(Stamp { size: seen.size + 1, ..seen })).await, Err(Problem::Other(_))));
    assert_eq!(put(None).await, Err(Problem::Exists));
    put(Some(seen)).await.unwrap();
    let now = there(root.clone(), true, look).await.unwrap();
    let Some(Node::File(seen)) = now.nodes.get(gone).copied() else { panic!("{gone}") };
    let deleted = delete(seen).await;
    if to.kind == zdm_servers::Protocol::Ftps {
        assert!(deleted.is_err(), "never over FTP");
        return;
    }
    deleted.unwrap();
    let still = there(root.clone(), true, look).await.unwrap();
    assert!(!still.nodes.contains_key(gone) && still.nodes.len() == on_server.nodes.len() - 1);
}
