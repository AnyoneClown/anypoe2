//! One limited request, from the moment it has its place in the limit until its answer has come.

use super::answer::{cut_off, header, judge, not_delivered, offline, receive, Failure, Response, TradeError};
use super::ratelimit::{RateGate, Ticket};
use super::route::{Address, Kind};
use super::routes::Server;
use super::Routes;
use std::sync::Arc;
use std::time::Instant;

/// A place in the limit of an address. It may be used in any thread, and it is given back if it is not used.
pub struct Place {
    routes: Routes,
    address: Arc<Address>,
    kind: Kind,
    taken: Instant,
    /// Until the gate has been told what has become of the request.
    ticket: Option<Ticket>,
    /// Trade may have got the request, and then it counts.
    is_sent: bool,
}

impl Place {
    pub(super) fn new(routes: Routes, address: Arc<Address>, kind: Kind, ticket: Ticket) -> Self {
        Self { routes, address, kind, taken: Instant::now(), ticket: Some(ticket), is_sent: false }
    }

    #[cfg(test)]
    pub(super) fn name(&self) -> String {
        self.address.name()
    }

    /// Takes as long as the answer does. [`TradeError::Limited`] means that the address is to blame, and that
    /// another one may do better.
    pub fn send(mut self, request: impl FnOnce(&Address) -> Result<Response, ureq::Error>) -> Result<String, TradeError> {
        self.is_sent = true;
        let answer = match request(&self.address) {
            Ok(response) => self.receive(response),
            Err(e) => {
                self.is_sent = !not_delivered(&e);
                Err(Failure { error: offline(&e), address: true })
            }
        };
        let done = self.routes.lock().note(&self.address, Some(self.kind), self.taken, answer);
        done.unwrap_or_else(|| Err(TradeError::Limited(Instant::now())))
    }

    fn receive(&mut self, response: Response) -> Result<String, Failure> {
        let status = response.status().as_u16();
        let retry_after = (status == 429).then(|| header(&response, "retry-after").parse().unwrap_or(60));
        let names = header(&response, "x-rate-limit-rules").to_lowercase();
        let joined = |suffix: &str| {
            let all: Vec<&str> = names.split(',').map(|n| header(&response, &format!("x-rate-limit-{}{suffix}", n.trim()))).collect();
            all.join(",")
        };
        let (limits, states) = (joined(""), joined("-state"));
        self.tell(|gate, ticket, now| gate.on_response(ticket, now, &limits, &states, retry_after));
        if status == 429 {
            return Err(Failure { error: TradeError::Limited(Instant::now()), address: true });
        }
        let body = receive(response).map_err(|e| Failure { error: cut_off(&e), address: true })?;
        judge(Server::Trade, status, body).map_err(|error| Failure { address: matches!(error, TradeError::Refused(_)), error })
    }

    /// Tells the gate what has become of the request.
    fn tell(&mut self, news: impl FnOnce(&mut RateGate, Ticket, f64)) {
        let Some(ticket) = self.ticket.take() else { return };
        let mut all = self.routes.lock();
        let now = all.now();
        if let Some(route) = all.find(&self.address) {
            news(route.gate_mut(self.kind), ticket, now);
        }
    }
}

/// Whatever happens, the gate does not wait for the answer forever.
impl Drop for Place {
    fn drop(&mut self) {
        let is_sent = self.is_sent;
        self.tell(|gate, ticket, now| if is_sent { gate.on_lost(ticket, now) } else { gate.on_not_delivered(ticket) });
    }
}
