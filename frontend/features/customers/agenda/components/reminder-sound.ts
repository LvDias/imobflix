const answersWithin = 1_000;

let audio: AudioContext | undefined;

// Until the person touches the page, the browser leaves `resume` without an answer.
export async function canSound() {
  try {
    audio ??= new AudioContext();
    if (audio.state !== "running") {
      await Promise.race([audio.resume(), new Promise((resolve) => setTimeout(resolve, answersWithin))]);
    }
    return audio.state === "running";
  } catch {
    return false;
  }
}

export async function playReminder() {
  if (!(await canSound()) || !audio) return false;
  for (const [index, frequency] of [880, 1175].entries()) {
    const start = audio.currentTime + index * 0.2;
    const note = audio.createOscillator();
    const volume = audio.createGain();
    note.frequency.value = frequency;
    volume.gain.setValueAtTime(0.001, start);
    volume.gain.exponentialRampToValueAtTime(0.3, start + 0.02);
    volume.gain.exponentialRampToValueAtTime(0.001, start + 0.6);
    note.connect(volume).connect(audio.destination);
    note.start(start);
    note.stop(start + 0.6);
  }
  return true;
}
