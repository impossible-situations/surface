import { island } from "@surface/island";

island("one-code", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const whole = () => input.value.length === input.maxLength;
  let sent = "";
  if (/\D/.test(input.value)) input.value = input.value.replace(/\D/g, "");
  input.addEventListener("beforeinput", (event) => {
    if (event.data && event.inputType === "insertText" && /\D/.test(event.data)) event.preventDefault();
  }, { signal });
  input.addEventListener("paste", (event) => {
    event.preventDefault();
    const digits = event.clipboardData!.getData("text").replace(/\D/g, "").slice(0, input.maxLength);
    if (!digits) return;
    input.value = digits;
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }, { signal });
  input.addEventListener("input", () => {
    if (!whole() || host.dataset.send !== "true" || sent === input.value) return;
    sent = input.value;
    input.form?.requestSubmit();
  }, { signal });
  return {};
});
