//! The `weave pr-review` markdown: verdict and next steps first, then the
//! evidence, with the longest lists last and folded away.

use crate::blast::{self, BlastReport};

use super::{
    Finding, HIGH_EXPORTED, HIGH_FANOUT, MEDIUM_FANOUT, RiskLevel, Severity, lanes_markdown,
    risk_header, stack_markdown, stale_base_markdown,
};

/// Findings listed in markdown before "and N more". Blockers are always
/// listed; JSON output keeps every finding.
pub(super) const FINDINGS_BUDGET: usize = 50;
/// Names printed per finding that needs a decision.
const ITEMS_SHOWN: usize = 12;
/// Names printed per info finding, where the file is the point.
const INFO_ITEMS_SHOWN: usize = 5;

const PHANTOM_INFO_NOTE: &str = "Unresolved references in Rust, Go, Java, C and C++ files. The \
    build rejects an undefined name, so these are calls the resolver could not follow (method \
    calls, external types, enum variants, items the extractor does not index), not missing \
    symbols. `--fail-on info` gates on them; waive one with `--waive phantom:<file>`.\n\n";

/// Everything one report prints. `collapse` picks `<details>` toggles
/// (markdown on GitHub) over flat lists (the HTML report's `<pre>`).
pub(super) struct ReportView<'a> {
    pub(super) stale_behind: Option<usize>,
    pub(super) risk: RiskLevel,
    pub(super) base: &'a str,
    pub(super) report: &'a BlastReport,
    pub(super) stack_ref: Option<&'a str>,
    pub(super) cumulative: Option<&'a BlastReport>,
    pub(super) lanes: &'a [(String, BlastReport, RiskLevel)],
    pub(super) findings: &'a [Finding],
    pub(super) waive: &'a [String],
    pub(super) collapse: bool,
}

/// Why the label is what it is, in the thresholds' own terms.
fn risk_reason(risk: RiskLevel, impacted: usize, exported: usize) -> String {
    let symbols = blast::plural(impacted, "impacted symbol");
    let exports = blast::plural(exported, "exported symbol");
    match risk {
        RiskLevel::Critical => format!(
            "{symbols} (fan-out is high from {HIGH_FANOUT}) and {exports} edited directly; \
             Critical needs both."
        ),
        RiskLevel::High if impacted >= HIGH_FANOUT => {
            format!("{symbols}; High starts at {HIGH_FANOUT}, and no exported symbol was edited.")
        }
        RiskLevel::High => format!("{exports} edited directly; High starts at {HIGH_EXPORTED}."),
        RiskLevel::Medium => format!(
            "{symbols} and {exports} edited directly; Medium starts at {MEDIUM_FANOUT} \
             impacted symbols or one exported symbol."
        ),
        RiskLevel::Low => format!(
            "{symbols}, no exported symbol edited; Medium starts at {MEDIUM_FANOUT} impacted \
             symbols."
        ),
    }
}

fn unwaived(v: &ReportView, severity: Severity) -> usize {
    v.findings
        .iter()
        .filter(|f| f.severity == severity && !v.waive.contains(&f.id))
        .count()
}

fn next_steps(v: &ReportView) -> Vec<String> {
    let mut steps = Vec::new();
    let blockers = unwaived(v, Severity::Blocker);
    if blockers > 0 {
        steps.push(format!(
            "Resolve {}, or waive one with `weave pr-review --waive <id> --reason <text>`.",
            blast::plural(blockers, "blocker")
        ));
    }
    let warnings = unwaived(v, Severity::Warning);
    if warnings > 0 {
        steps.push(format!("Review {}.", blast::plural(warnings, "warning")));
    }
    let (api, _) = blast::split_exports(v.report);
    if !api.is_empty() {
        steps.push(format!(
            "Run `weave check-contracts` in repos that link to this one: {} edited.",
            blast::plural(api.len(), "exported API symbol")
        ));
    }
    let test_files = blast::test_files(v.report).len();
    if test_files > 0 {
        steps.push(format!(
            "Run the {} listed under Tests to run.",
            blast::plural(test_files, "test file")
        ));
    }
    steps.extend(largest_modules(v));
    steps
}

fn largest_modules(v: &ReportView) -> Option<String> {
    let broad = matches!(v.risk, RiskLevel::High | RiskLevel::Critical);
    (broad && v.report.modules.len() > 1).then(|| {
        let top: Vec<String> = v
            .report
            .modules
            .iter()
            .take(3)
            .map(|(label, _, symbols, _)| format!("`{label}` ({symbols})"))
            .collect();
        format!("Largest impacted modules: {}.", top.join(", "))
    })
}

fn next_steps_markdown(v: &ReportView) -> String {
    let steps = next_steps(v);
    if steps.is_empty() {
        return String::new();
    }
    let list: Vec<String> = steps.iter().map(|step| format!("- {step}")).collect();
    format!("### Next steps\n\n{}\n\n", list.join("\n"))
}

/// ` — `a`, `b`, and 3 more`: the names behind a grouped finding.
fn names_tail(items: &[String], limit: usize) -> String {
    if items.is_empty() {
        return String::new();
    }
    let shown: Vec<String> = items.iter().take(limit).map(|n| format!("`{n}`")).collect();
    match items.len().saturating_sub(limit) {
        0 => format!(" — {}", shown.join(", ")),
        more => format!(" — {}, and {more} more", shown.join(", ")),
    }
}

fn tally(findings: &[Finding]) -> String {
    let count = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
    let mut parts = Vec::new();
    for (severity, word) in [
        (Severity::Blocker, "blocker"),
        (Severity::Warning, "warning"),
    ] {
        if count(severity) > 0 {
            parts.push(blast::plural(count(severity), word));
        }
    }
    if count(Severity::Info) > 0 {
        parts.push(format!("{} info", count(Severity::Info)));
    }
    parts.join(" · ")
}

fn bullet(finding: &Finding, waived: &[String]) -> String {
    let mark = if waived.contains(&finding.id) {
        " _(waived)_"
    } else {
        ""
    };
    format!(
        "- **[{}]** {}{}{} (`{}`)\n",
        finding.severity.as_str(),
        finding.message,
        names_tail(&finding.items, ITEMS_SHOWN),
        mark,
        finding.id
    )
}

fn actionable_list(findings: &[&Finding], waived: &[String]) -> String {
    let (blockers, rest): (Vec<&Finding>, Vec<&Finding>) = findings
        .iter()
        .copied()
        .partition(|f| f.severity == Severity::Blocker);
    let room = FINDINGS_BUDGET.saturating_sub(blockers.len());
    let omitted = rest.len().saturating_sub(room);
    let mut out = String::new();
    for finding in blockers.into_iter().chain(rest.into_iter().take(room)) {
        out.push_str(&bullet(finding, waived));
    }
    if omitted > 0 {
        out.push_str(&format!(
            "- _...and {omitted} more finding(s), none of them blockers; `--format json` lists all._\n"
        ));
    }
    out.push('\n');
    out
}

fn info_block(info: &[&Finding], collapse: bool) -> String {
    if info.is_empty() {
        return String::new();
    }
    let lines: Vec<String> = info
        .iter()
        .map(|f| format!("- {}{}", f.message, names_tail(&f.items, INFO_ITEMS_SHOWN)))
        .collect();
    let note = if info.iter().any(|f| f.id.starts_with("phantom:")) {
        PHANTOM_INFO_NOTE
    } else {
        ""
    };
    let toggle = format!("{} info finding(s), not gated by default", info.len());
    let body = format!("{note}{}", lines.join("\n"));
    if collapse {
        blast::details(&toggle, &body)
    } else {
        format!("**{toggle}**\n\n{body}\n\n")
    }
}

pub(super) fn findings_markdown(findings: &[Finding], waived: &[String], collapse: bool) -> String {
    if findings.is_empty() {
        return String::new();
    }
    let (info, actionable): (Vec<&Finding>, Vec<&Finding>) =
        findings.iter().partition(|f| f.severity == Severity::Info);
    format!(
        "### Findings\n\n{}\n\n{}{}",
        tally(findings),
        actionable_list(&actionable, waived),
        info_block(&info, collapse)
    )
}

/// `--format md` and `--format html` share this one body, so the two can
/// differ only in presentation, never in content.
pub(super) fn render_report_markdown(v: &ReportView) -> String {
    let report = v.report;
    let mut out = String::from("## Weave PR Review\n\n");
    out.push_str(&stale_base_markdown(v.stale_behind, v.base));
    out.push_str(&risk_header(v.risk, report));
    out.push_str(&format!(
        "Why: {}\n\n",
        risk_reason(v.risk, report.impacted.len(), report.exported_touched.len())
    ));
    out.push_str(&format!(
        "{} · base `{}`\n\n",
        blast::facts_line(report),
        v.base
    ));
    out.push_str(&stack_markdown(v.stack_ref, v.base, v.cumulative));
    out.push_str(&lanes_markdown(v.lanes));
    if report.changed_files.is_empty() {
        out.push_str("_No file changes on the PR side of this range._\n");
        return out;
    }
    out.push_str(&next_steps_markdown(v));
    out.push_str(&findings_markdown(v.findings, v.waive, v.collapse));
    out.push_str(&blast::exports_section(report, v.collapse));
    out.push_str(&blast::tests_section(report, v.collapse));
    out.push_str(&blast::impact_section(report, v.collapse));
    out.push_str(&blast::changed_files_block(report, v.collapse));
    out.push_str(&blast::footer_notes(report));
    out
}
