//! Reads what WebDAV and S3 answer. Knows nothing of entities a document defines itself, which could grow without end.
use quick_xml::events::Event;

use crate::Problem;

/// A thing has begun, or ended with these words in it. Names come without what stands before a colon.
pub enum Step<'a> {
    Open(&'a str),
    /// Something that is written in the thing that has just begun.
    With(&'a str, &'a str),
    Close(&'a str, &'a str),
}

pub fn strange() -> Problem {
    Problem::Other("ZDM doesn’t understand its answer. Is the address right?".into())
}

pub fn read(xml: &str, mut on: impl FnMut(Step<'_>)) -> Result<(), Problem> {
    let mut reader = quick_xml::Reader::from_str(xml);
    let mut words = String::new();
    loop {
        match reader.read_event().map_err(|_| strange())? {
            Event::Start(tag) => {
                words.clear();
                on(Step::Open(&String::from_utf8_lossy(tag.local_name().as_ref())));
                for with in tag.attributes().flatten() {
                    let name = String::from_utf8_lossy(with.key.local_name().as_ref()).into_owned();
                    on(Step::With(&name, &String::from_utf8_lossy(&with.value)));
                }
            }
            Event::Empty(tag) => {
                let name = String::from_utf8_lossy(tag.local_name().as_ref()).into_owned();
                on(Step::Open(&name));
                on(Step::Close(&name, ""));
            }
            Event::Text(text) => words += &text.decode().map_err(|_| strange())?,
            Event::CData(text) => words += &text.decode().map_err(|_| strange())?,
            Event::GeneralRef(what) => {
                let name = what.decode().map_err(|_| strange())?;
                if let Ok(Some(c)) = what.resolve_char_ref() {
                    words.push(c);
                } else {
                    words += quick_xml::escape::resolve_predefined_entity(&name).ok_or_else(strange)?;
                }
            }
            Event::End(tag) => {
                on(Step::Close(&String::from_utf8_lossy(tag.local_name().as_ref()), &words));
                words.clear();
            }
            Event::Eof => return Ok(()),
            _ => {}
        }
    }
}
