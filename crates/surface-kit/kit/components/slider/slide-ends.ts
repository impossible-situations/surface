import { ends } from "@surface/ends";
import { island } from "@surface/island";

island("slide-ends", (host, parts, signal) => {
  const { lang } = document.documentElement;
  const { before, after } = host.dataset;
  const inputs = [...host.querySelectorAll("input")];
  const say = (value: number) => `${before ?? ""}${value.toLocaleString(lang)}${after ?? ""}`;
  ends(host, inputs, (values) => {
    if (inputs[1]) parts.fill.setAttribute("x1", values[0]);
    parts.fill.setAttribute("x2", values.at(-1));
    parts.said.textContent = values.map(say).join(" – ");
    inputs.forEach((input, i) => (input.ariaValueText = say(values[i]!)));
  }, signal);
  return {};
});
