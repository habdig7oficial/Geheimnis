// Geheimnis: a compiler from Lisp to esoteric platforms (Rule 110, Game of Life).
// Copyright (C) 2026 Mateus Felipe da Silveira Vieira
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Error messages pointing into the source.

use crate::ast::{SourceFile, Span};
use std::fmt;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    /// Text attached to the underlined span.
    pub label: Option<String>,
    pub notes: Vec<String>,
}

impl Diagnostic {
    pub fn new(span: Span, message: impl Into<String>) -> Self {
        Diagnostic { span, message: message.into(), label: None, notes: Vec::new() }
    }

    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// One line: `file:line:col: message`.
    pub fn short(&self, file: &SourceFile) -> String {
        let (l, c) = file.line_col(self.span.start);
        format!("{}:{l}:{c}: {}", file.name, self.message)
    }

    /// Multi-line report with the source excerpt underlined.
    pub fn render(&self, file: &SourceFile, color: bool) -> String {
        use ariadne::{Config, IndexType, Label, Report, ReportKind, Source};
        let name = file.name.as_str();
        let end = file.text.len();
        let span = self.span.start.min(end)..self.span.end.min(end).max(self.span.start.min(end));
        let label = Label::new((name, span.clone())).with_message(self.label.as_deref().unwrap_or("here"));
        let mut report = Report::build(ReportKind::Error, (name, span))
            .with_config(Config::default().with_color(color).with_index_type(IndexType::Byte))
            .with_message(&self.message)
            .with_label(label);
        for n in &self.notes {
            report = report.with_note(n);
        }
        let mut out = Vec::new();
        if report.finish().write((name, Source::from(file.text.as_str())), &mut out).is_err() {
            return self.short(file);
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

/// Every error found in one file.
#[derive(Debug, Clone)]
pub struct Diagnostics {
    pub file: Rc<SourceFile>,
    pub list: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn render(&self, color: bool) -> String {
        self.list.iter().map(|d| d.render(&self.file, color)).collect()
    }
}

impl fmt::Display for Diagnostics {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines: Vec<_> = self.list.iter().map(|d| d.short(&self.file)).collect();
        f.write_str(&lines.join("\n"))
    }
}

impl std::error::Error for Diagnostics {}

impl From<Diagnostics> for gh_pass::Error {
    fn from(d: Diagnostics) -> Self {
        gh_pass::Error::new("syntax", d.to_string())
    }
}
