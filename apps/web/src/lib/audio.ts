let ctx: AudioContext | null = null;

function ac(): AudioContext {
  if (!ctx) ctx = new AudioContext();
  return ctx;
}

export async function playWarning(soundId = "warning") {
  const audio = ac();
  if (audio.state === "suspended") await audio.resume();
  const now = audio.currentTime;
  const freqs = soundId === "warning" ? [880, 660, 880, 520] : [440, 550, 660];
  freqs.forEach((freq, i) => {
    const osc = audio.createOscillator();
    const gain = audio.createGain();
    osc.type = "sawtooth";
    osc.frequency.value = freq;
    gain.gain.setValueAtTime(0.0001, now);
    const t0 = now + i * 0.22;
    gain.gain.exponentialRampToValueAtTime(0.18, t0 + 0.02);
    gain.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.2);
    osc.connect(gain);
    gain.connect(audio.destination);
    osc.start(t0);
    osc.stop(t0 + 0.22);
  });
}
