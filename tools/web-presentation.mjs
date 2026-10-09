// Browser diagnostic for any running WebShell. No engine or design changes.
// Supply an input factory; observations include worker transfer and pixel upload.
export async function measurePresentation(shell, inputAt, frames = 96) {
  const nextFrame = () => new Promise(requestAnimationFrame);
  const inputs = new Map();
  const replies = [];
  const shown = [];
  const observed = new WeakMap();
  const engine = shell.engine;
  const tick = engine.tick;
  const present = shell.present;
  const summarize = (values) => {
    const sorted = values.toSorted((a, b) => a - b);
    return sorted.length ? {
      count: sorted.length, median: sorted[Math.floor(sorted.length / 2)],
      p95: sorted[Math.floor(sorted.length * 0.95)], max: sorted.at(-1),
    } : null;
  };
  engine.tick = function(time) {
    const started = performance.now();
    return Promise.resolve(tick.call(this, time)).then((output) => {
      const ready = performance.now();
      const sample = { started, ready, roundTrip: ready - started, latencies: [] };
      for (const acknowledgement of output.inputs ?? []) {
        const sent = inputs.get(Number(acknowledgement.id));
        if (sent !== undefined) {
          sample.latencies.push(ready - sent);
          inputs.delete(Number(acknowledgement.id));
        }
      }
      replies.push(sample);
      if (output.frame) observed.set(output.frame, sample);
      return output;
    });
  };
  shell.present = function(frame) {
    const started = performance.now();
    present.call(this, frame);
    const finished = performance.now();
    const sample = observed.get(frame);
    if (sample) shown.push({ ...sample, finished, upload: finished - started });
  };
  try {
    if (document.visibilityState !== 'visible') throw new Error('A visible tab is required');
    for (let index = 0; index < frames; index++) {
      await nextFrame();
      const started = performance.now();
      inputs.set(shell.input(inputAt(index)), started);
    }
    const deadline = performance.now() + 10_000;
    while (inputs.size || shell.tickInFlight || shell.dirty) {
      if (performance.now() > deadline) throw new Error('The input stream did not settle');
      await nextFrame();
    }
    const intervals = shown.slice(1).map((sample, index) => sample.finished - shown[index].finished);
    return {
      frames, replies: replies.length, presented: shown.length,
      workerRoundTripMs: summarize(replies.map((sample) => sample.roundTrip)),
      inputAcknowledgementMs: summarize(replies.flatMap((sample) => sample.latencies)),
      pixelUploadMs: summarize(shown.map((sample) => sample.upload)),
      presentationIntervalMs: summarize(intervals),
      presentedPerSecond: intervals.length ? 1000 * intervals.length / intervals.reduce((a, b) => a + b, 0) : 0,
      samples: shown,
    };
  } finally {
    engine.tick = tick;
    shell.present = present;
  }
}
