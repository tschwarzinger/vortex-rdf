//! Keeps on the next sort key of a served index run.

use super::*;
use crate::store::IndexType;

/// The codes of `terms` (N-Triples spellings) in `store`'s dictionary.
async fn codes(store: &VortexRdfStore, terms: &[String]) -> Vec<TermCode> {
    let dict = store.dict_reader().unwrap();
    let mut codes = Vec::new();
    for term in terms {
        codes.push(dict.encode(term).await.unwrap().expect(term));
    }
    codes
}

/// A keep of a served run on the index's next sort key (the object of a
/// predicate's `index:posg` run) locates the rows each kept code or range
/// spans instead of testing every row of the run, tombstones still dropped;
/// a keep on any other column tests the rows. Each keeps what the in-memory
/// store keeps.
#[tokio::test]
async fn a_keep_on_the_next_sort_key_of_a_run_is_located() {
    let quads = modular_quads(20_000, 7, 11);
    let (_dir, path) = write_store_file(
        quads.clone(),
        LayoutStrategy::Dictionary,
        vec![IndexType::SecondaryByCopy],
    )
    .await;
    let doomed = quads.iter().step_by(13);
    let file = delete_all(
        &VortexRdfStore::from_file(&path).await.unwrap(),
        doomed.clone(),
    )
    .await;
    let memory = delete_all(
        &built_store(quads.clone(), LayoutStrategy::Dictionary, vec![]).await,
        doomed,
    )
    .await;
    let objects: Vec<String> = [2, 5, 9]
        .iter()
        .map(|i| format!("\"object {i}\""))
        .collect();
    let subjects: Vec<String> = [9, 16, 4_003]
        .iter()
        .map(|i| format!("<http://example.org/s{i:02}>"))
        .collect();
    assert_eq!(codes(&file, &objects).await, codes(&memory, &objects).await);
    assert_eq!(
        codes(&file, &subjects).await,
        codes(&memory, &subjects).await
    );
    let object_codes = codes(&file, &objects).await;
    let (lo, hi) = (object_codes[0], object_codes[1]);
    let p2 = iri("p2");
    for (name, column, keep, located) in [
        (
            "object set",
            QuadColumn::O,
            Keep::set(object_codes.clone()),
            1,
        ),
        ("object range", QuadColumn::O, Keep::range(lo..hi), 1),
        (
            "subject set",
            QuadColumn::S,
            Keep::set(codes(&file, &subjects).await),
            0,
        ),
    ] {
        let view = matched_view(&file, None, Some(&p2), None, None).await;
        let rec = Recorder::start();
        let kept = view.keep(column, &keep).await.unwrap();
        assert_eq!(
            rec.count_where(|event| matches!(event, Event::KeepLocatedInRun(_))),
            located,
            "{name}"
        );
        let memory_kept = matched_view(&memory, None, Some(&p2), None, None)
            .await
            .keep(column, &keep)
            .await
            .unwrap();
        let rows = sorted_rows(&kept).await;
        assert!(!rows.is_empty(), "{name}");
        assert_eq!(rows, sorted_rows(&memory_kept).await, "{name}");
    }
}
