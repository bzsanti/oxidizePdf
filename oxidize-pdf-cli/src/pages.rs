use anyhow::{bail, Context, Result};
use std::collections::HashSet;

pub fn select(specification: Option<&str>, page_count: u32) -> Result<Vec<u32>> {
    let Some(specification) = specification else {
        return Ok((0..page_count).collect());
    };
    if specification.eq_ignore_ascii_case("all") {
        return Ok((0..page_count).collect());
    }
    if specification.trim().is_empty() {
        bail!("page selection is empty; pages start at 1");
    }

    let mut pages = Vec::new();
    let mut seen = HashSet::new();
    for token in specification.split(',') {
        let token = token.trim();
        let (first, last) = if let Some((first, last)) = token.split_once('-') {
            (parse_number(first)?, parse_number(last)?)
        } else {
            let number = parse_number(token)?;
            (number, number)
        };
        if first > last {
            bail!("page range {token} is reversed");
        }
        if last > page_count {
            bail!("page {last} exceeds document page count {page_count}");
        }
        for number in first..=last {
            if !seen.insert(number) {
                bail!("page {number} was selected more than once");
            }
            pages.push(number - 1);
        }
    }
    Ok(pages)
}

fn parse_number(value: &str) -> Result<u32> {
    let number: u32 = value.trim().parse().with_context(|| {
        format!("invalid page number {value:?}; expected a one-based positive integer")
    })?;
    if number == 0 {
        bail!("page numbers start at 1");
    }
    Ok(number)
}
