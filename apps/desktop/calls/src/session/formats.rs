//! The formats of the call. Nothing on the way converts a picture, so everyone sends what every device that receives
//! can show. When a running picture is in a format that is no longer among those, it goes out again in one that is:
//! the camera stays on, and nobody is told anything of it.

use super::*;

impl Inner {
    /// What is shared from now on. A format that comes back is for the tracks that are started later.
    pub(super) fn share(self: &Rc<Self>, formats: Formats) {
        self.known.borrow_mut().formats = formats.video;
        self.step(|inner| async move { inner.convert().await });
    }

    /// Sends every picture again whose format the call no longer shares, and those that are still to be sent again.
    pub(super) async fn convert(self: &Rc<Self>) {
        let Some(device) = &self.options.device else {
            return;
        };
        let leaving: Vec<_> = {
            let known = self.known.borrow();
            let shared = |format: &str| {
                let mut all = known.formats.iter();
                all.any(|shared| shared.eq_ignore_ascii_case(format))
            };
            // Sent again it would be no better where this device has none of them.
            let able = known.formats.iter().any(|format| device.sends(format));
            let ready = known.channel.is_some() && known.send.is_some();
            let pictures = known.published.iter().filter(|(source, local)| {
                let picture = ready && source.kind() == Kind::Video;
                // A camera that ended is about to be replaced, and looks here again then.
                let runs = !local.track.borrow().ended();
                let strange = able && !shared(&local.device.format());
                picture && runs && (local.closed.get() || strange)
            });
            pictures
                .map(|(source, local)| (*source, local.clone()))
                .collect()
        };
        for (source, local) in leaving {
            self.convert_one(source, &local).await;
        }
    }

    async fn convert_one(self: &Rc<Self>, source: Source, local: &Rc<Published>) {
        let number = {
            let mut known = self.known.borrow_mut();
            let still = known.published.get(&source);
            if still.is_none_or(|still| !Rc::ptr_eq(still, local)) {
                return;
            }
            // A device has one producer of a source: the old one is closed right before the new one is asked for.
            if !local.closed.get() {
                let old = local.producer.borrow().clone();
                known.replaced.insert(source, old);
            }
            known.channel.as_ref().map(|channel| channel.number)
        };
        let (track, before) = (local.track.borrow().clone(), local.device.format());
        let made = self.produce(source, track, local.paused.get(), Some(before));
        let made = made.await;
        let mut known = self.known.borrow_mut();
        let asked = known.replaced.remove(&source).is_none();
        if made.is_err() && !asked {
            // Nothing was asked of the server: the old one goes on for whoever can show it.
            return;
        }
        let still = known.published.get(&source);
        let still = still.is_some_and(|still| Rc::ptr_eq(still, local));
        let mut again = None;
        if let Some(trouble) = made.err().filter(|_| still) {
            let same = known.channel.as_ref().map(|channel| channel.number) == number;
            let tries = local.tries.get();
            if !same || known.send.is_none() {
                // The connection was lost on the way. The track is kept and published when it is set up again.
                known.unfinished = true;
            } else if trouble.passes() && tries < RETRIES.len() {
                local.tries.set(tries + 1);
                again = Some(RETRIES[tries]);
            } else {
                let stopped = trouble.because("stopped");
                let why = if stopped { "policy" } else { "failed" };
                known.published.remove(&source);
                known.stopped.insert(source, why.into());
            }
        }
        drop(known);
        if !local.closed.replace(true) {
            local.device.close();
        }
        if let Some(wait) = again {
            let inner = Rc::downgrade(self);
            self.turns.after(wait, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.step(|inner| async move { inner.convert().await });
                }
            });
        }
        self.changed();
    }

    /// Closes this device's own producer right before another one of the same track takes its place. Its end is waited
    /// for, and not only the answer: a host may have stopped it in that moment, and that is not undone here.
    pub(super) async fn give_up(
        self: &Rc<Self>,
        source: Source,
        producer: String,
    ) -> Result<(), Trouble> {
        let told = {
            let mut known = self.known.borrow_mut();
            let (tell, told) = oneshot::channel();
            // One the server never told of ends without a word as well.
            if known.producers.iter().any(|it| it.id == producer) {
                known.ending.insert(producer.clone(), tell);
            }
            known.given_up.insert(producer.clone());
            told
        };
        let payload = json!({ "producer": producer });
        let closed = self.ask(Method::CloseProducer, payload).await;
        if closed.is_ok() {
            let (inner, late) = (Rc::downgrade(self), producer.clone());
            let timer = self.turns.after(END_WAIT, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.known.borrow_mut().ending.remove(&late);
                }
            });
            let _ = told.await;
            self.turns.stop(timer);
        }
        let mut known = self.known.borrow_mut();
        known.ending.remove(&producer);
        closed?;
        if known.published.contains_key(&source) {
            Ok(())
        } else {
            Err(unavailable())
        }
    }
}
