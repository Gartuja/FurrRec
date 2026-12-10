export interface VideoFilterPreset {
  id: string;
  name: string;
  description: string;
  badge: string;
  buildCss: (intensity: number) => string;
}

export const VIDEO_FILTERS: VideoFilterPreset[] = [
  {
    id: "none",
    name: "Natural",
    description: "Sem alteração de cor — máxima nitidez original e 0% de carga extra.",
    badge: "Original",
    buildCss: () => "none",
  },
  {
    id: "vivid",
    name: "Game Vivid",
    description: "Aumenta vibração das cores e contraste para jogos e webcam.",
    badge: "Vibrante",
    buildCss: (t) => {
      const k = t / 100;
      const sat = 1 + 0.38 * k;
      const con = 1 + 0.1 * k;
      const bri = 1 + 0.03 * k;
      return `saturate(${sat.toFixed(2)}) contrast(${con.toFixed(2)}) brightness(${bri.toFixed(2)})`;
    },
  },
  {
    id: "cinema",
    name: "Cinematográfico",
    description: "Contraste profundo com tons suaves estilo filme.",
    badge: "Cinema",
    buildCss: (t) => {
      const k = t / 100;
      const con = 1 + 0.18 * k;
      const sat = 1 - 0.12 * k;
      const bri = 1 - 0.04 * k;
      return `contrast(${con.toFixed(2)}) saturate(${sat.toFixed(2)}) brightness(${bri.toFixed(2)})`;
    },
  },
  {
    id: "warm",
    name: "Quente (Warm)",
    description: "Realce dourado e pele mais natural na webcam.",
    badge: "Quente",
    buildCss: (t) => {
      const k = t / 100;
      const sep = 0.24 * k;
      const sat = 1 + 0.14 * k;
      return `sepia(${sep.toFixed(2)}) saturate(${sat.toFixed(2)})`;
    },
  },
  {
    id: "cool",
    name: "Frio (Cyber)",
    description: "Tom azulado moderno estilo estúdio gamer.",
    badge: "Cyber",
    buildCss: (t) => {
      const k = t / 100;
      const hue = (-12 * k).toFixed(1);
      const sat = (1 + 0.12 * k).toFixed(2);
      const con = (1 + 0.06 * k).toFixed(2);
      return `hue-rotate(${hue}deg) saturate(${sat}) contrast(${con})`;
    },
  },
  {
    id: "bw",
    name: "Preto & Branco",
    description: "Monocromático com alto contraste nítido.",
    badge: "Noir",
    buildCss: (t) => {
      const k = t / 100;
      const gray = k.toFixed(2);
      const con = (1 + 0.18 * k).toFixed(2);
      return `grayscale(${gray}) contrast(${con})`;
    },
  },
  {
    id: "sepia",
    name: "Sépia Retrô",
    description: "Estética vintage quente e nostálgica.",
    badge: "Retrô",
    buildCss: (t) => {
      const k = t / 100;
      return `sepia(${(0.85 * k).toFixed(2)}) contrast(${(1 + 0.06 * k).toFixed(2)})`;
    },
  },
  {
    id: "night",
    name: "Noturno Suave",
    description: "Reduz brilho forte para ambientes escuros e streams noturnas.",
    badge: "Noturno",
    buildCss: (t) => {
      const k = t / 100;
      return `brightness(${(1 - 0.12 * k).toFixed(2)}) contrast(${(1 + 0.08 * k).toFixed(2)}) saturate(${(1 - 0.08 * k).toFixed(2)})`;
    },
  },
];

export function resolveCssFilter(enabled: boolean, filterId: string, intensity: number): string {
  if (!enabled || filterId === "none") return "none";
  const preset = VIDEO_FILTERS.find((f) => f.id === filterId);
  return preset ? preset.buildCss(intensity) : "none";
}
