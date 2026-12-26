import { ends } from "@surface/ends";
import { island } from "@surface/island";

island("ui-slider", (host, parts, signal) => {
  const lang = document.documentElement.lang || undefined;
  const { before, after } = host.dataset;
  const { fill, said } = parts;
  const inputs = [...host.querySelectorAll("input")];
  const say = (value: number) => `${before ?? ""}${value.toLocaleString(lang)}${after ?? ""}`;
  ends(
    host,
    inputs,
    (values) => {
      if (inputs[1]) fill.setAttribute("x1", String(values[0]));
      fill.setAttribute("x2", String(values.at(-1)));
      said.textContent = values.map(say).join(" – ");
      inputs.forEach((input, i) => (input.ariaValueText = say(values[i]!)));
    },
    signal,
  );
});
