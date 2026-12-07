//! Aggregated figures for nodes and projects.

use super::{Billed, Billing, Invoice, Minutes, Node, NodeKind, Project, TimeLog};

/// Figures summed over a node or project and everything beneath it.
///
/// `estimate` is not a plain sum: see [`Node::totals`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Totals {
    pub minutes: Minutes,
    pub billable_minutes: Minutes,
    pub out_of_scope_minutes: Minutes,
    pub amount: f64,
    pub in_scope_amount: f64,
    pub out_of_scope_amount: f64,
    pub estimate: Option<Minutes>,
}

impl Totals {
    pub fn non_billable_minutes(&self) -> Minutes {
        self.minutes - self.billable_minutes
    }

    pub fn in_scope_minutes(&self) -> Minutes {
        self.minutes - self.out_of_scope_minutes
    }

    /// Adds the time and money figures of one time log; `estimate` is left alone.
    pub fn add_log(&mut self, log: &TimeLog) {
        let amount = log.amount();
        self.minutes += log.minutes;
        if log.billable {
            self.billable_minutes += log.minutes;
        }
        self.amount += amount;
        if log.out_of_scope {
            self.out_of_scope_minutes += log.minutes;
            self.out_of_scope_amount += amount;
        } else {
            self.in_scope_amount += amount;
        }
    }

    /// Adds the time and money figures of `other`; `estimate` is left alone.
    fn add_figures(&mut self, other: &Totals) {
        self.minutes += other.minutes;
        self.billable_minutes += other.billable_minutes;
        self.out_of_scope_minutes += other.out_of_scope_minutes;
        self.amount += other.amount;
        self.in_scope_amount += other.in_scope_amount;
        self.out_of_scope_amount += other.out_of_scope_amount;
    }
}

/// Sums the `Some` values; `None` when there are none.
fn sum_estimates(totals: impl Iterator<Item = Totals>) -> Option<Minutes> {
    totals.filter_map(|t| t.estimate).reduce(|a, b| a + b)
}

impl Node {
    /// Own logs plus all descendants. The estimate is the node's own when set,
    /// otherwise the sum of its children's estimates, otherwise `None`.
    pub fn totals(&self) -> Totals {
        let mut t = Totals::default();
        self.logs.iter().for_each(|log| t.add_log(log));
        let children: Vec<Totals> = self.children.iter().map(Node::totals).collect();
        children.iter().for_each(|c| t.add_figures(c));
        t.estimate = self
            .estimate
            .or_else(|| sum_estimates(children.into_iter()));
        t
    }

    /// The estimate of the in-scope work: none for an out-of-scope node,
    /// otherwise the node's own when set, otherwise the sum of its children's.
    pub fn in_scope_estimate(&self) -> Option<Minutes> {
        if self.out_of_scope {
            return None;
        }
        self.estimate.or_else(|| {
            self.children
                .iter()
                .filter_map(Node::in_scope_estimate)
                .reduce(|a, b| a + b)
        })
    }

    /// A task is done when it has a done date; a feature when it has at least
    /// one child and all of them are done.
    pub fn is_done(&self) -> bool {
        match self.kind {
            NodeKind::Task => self.done.is_some(),
            NodeKind::Feature => {
                !self.children.is_empty() && self.children.iter().all(Node::is_done)
            }
        }
    }

    /// Own logs first, then those of the children in document order.
    pub fn logs_recursive(&self) -> Vec<&TimeLog> {
        self.logs
            .iter()
            .chain(self.children.iter().flat_map(|c| c.logs_recursive()))
            .collect()
    }
}

impl Project {
    /// Whether `log` is billed by the hour: every log of an hourly project,
    /// the out-of-scope ones of a fixed-price project.
    pub fn bills_by_hour(&self, log: &TimeLog) -> bool {
        self.billing == Billing::Hourly || log.out_of_scope
    }

    /// All features folded together; the estimate is the sum of the features'
    /// estimates when any feature has one.
    pub fn totals(&self) -> Totals {
        let features: Vec<Totals> = self.features.iter().map(Node::totals).collect();
        let mut t = Totals::default();
        features.iter().for_each(|f| t.add_figures(f));
        t.estimate = sum_estimates(features.into_iter());
        t
    }

    /// What counts against the budget, in euros: every amount on an hourly
    /// project, the in-scope amounts on a fixed-price one.
    pub fn spent(&self) -> f64 {
        let t = self.totals();
        match self.billing {
            Billing::Hourly => t.amount,
            Billing::Fixed => t.in_scope_amount,
        }
    }

    /// Budget left in euros; negative when overspent.
    pub fn remaining(&self) -> f64 {
        self.budget - self.spent()
    }

    /// Share of the budget spent, in percent; `None` when the budget is zero.
    pub fn consumed_percent(&self) -> Option<f64> {
        (self.budget > 0.0).then(|| self.spent() / self.budget * 100.0)
    }

    /// Every invoice with its amount in euros. An invoice for a period
    /// amounts to the time logs dated after the previous period's last day,
    /// up to and including its own.
    pub fn invoice_amounts(&self) -> Vec<(&Invoice, f64)> {
        let through = |i: &Invoice| match i.billed {
            Billed::Through(day) => Some(day),
            Billed::Amount(_) => None,
        };
        let mut periods: Vec<_> = self.invoices.iter().filter_map(through).collect();
        periods.sort_unstable();
        let logs = self.logs();
        let mut covered = std::collections::BTreeSet::new();
        self.invoices
            .iter()
            .map(|invoice| {
                let amount = match invoice.billed {
                    Billed::Amount(amount) => amount,
                    // A second invoice for the same last day finds nothing left.
                    Billed::Through(day) if !covered.insert(day) => 0.0,
                    Billed::Through(day) => {
                        let previous = periods.iter().rfind(|p| **p < day);
                        logs.iter()
                            .filter(|l| l.date <= day && previous.is_none_or(|p| l.date > *p))
                            .map(|l| l.amount())
                            .sum()
                    }
                };
                (invoice, amount)
            })
            .collect()
    }

    /// The sum of all invoices in euros.
    pub fn invoiced(&self) -> f64 {
        self.invoice_amounts().iter().map(|(_, a)| a).sum()
    }

    /// What the work done so far is worth to invoice, in euros: every amount
    /// on an hourly project; on a fixed-price one the in-scope amounts up to
    /// the budget plus the out-of-scope amounts.
    pub fn billable(&self) -> f64 {
        let t = self.totals();
        match self.billing {
            Billing::Hourly => t.amount,
            Billing::Fixed => t.in_scope_amount.min(self.budget) + t.out_of_scope_amount,
        }
    }

    /// The part of [`Project::billable`] not invoiced yet; negative when
    /// invoiced ahead of the work.
    pub fn not_invoiced(&self) -> f64 {
        self.billable() - self.invoiced()
    }

    /// On a fixed-price project, what is left to invoice until the whole
    /// price and the out-of-scope work so far are billed.
    pub fn to_invoice_in_total(&self) -> Option<f64> {
        (self.billing == Billing::Fixed)
            .then(|| self.budget + self.totals().out_of_scope_amount - self.invoiced())
    }

    /// Every time log of the project in document order.
    pub fn logs(&self) -> Vec<&TimeLog> {
        self.features
            .iter()
            .flat_map(Node::logs_recursive)
            .collect()
    }

    /// The estimated effort: of all work on an hourly project, of the
    /// in-scope work on a fixed-price one.
    pub fn estimated(&self) -> Option<Minutes> {
        match self.billing {
            Billing::Hourly => self.totals().estimate,
            Billing::Fixed => self
                .features
                .iter()
                .filter_map(Node::in_scope_estimate)
                .reduce(|a, b| a + b),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn node(kind: NodeKind, done: bool, children: Vec<Node>) -> Node {
        Node {
            kind,
            title: "n".into(),
            estimate: None,
            done: done.then(|| chrono::NaiveDate::from_ymd_opt(2026, 10, 9).unwrap()),
            out_of_scope: false,
            body_html: String::new(),
            logs: vec![],
            children,
            file: PathBuf::new(),
            line: 1,
        }
    }

    #[test]
    fn feature_without_children_is_not_done() {
        assert!(!node(NodeKind::Feature, false, vec![]).is_done());
    }

    #[test]
    fn feature_with_only_done_task_is_done() {
        let task = node(NodeKind::Task, true, vec![]);
        assert!(node(NodeKind::Feature, false, vec![task]).is_done());
    }

    #[test]
    fn feature_with_open_task_is_not_done() {
        let tasks = vec![
            node(NodeKind::Task, true, vec![]),
            node(NodeKind::Task, false, vec![]),
        ];
        assert!(!node(NodeKind::Feature, false, tasks).is_done());
    }
}
