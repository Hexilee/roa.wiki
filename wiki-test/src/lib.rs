#![cfg(doctest)]
use doc_comment::doctest;

doctest!("../../Cookbook.md", cookbook);
doctest!("../../Guide.md", guide);
