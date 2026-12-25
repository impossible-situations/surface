import { island } from "@surface/island";

island("ui-code", (host, parts, signal) => {
  const input = parts.input as HTMLInputElement;
  const clean = () => {
    const digits = input.value.replace(/\D/g, "").slice(0, input.maxLength > 0 ? input.maxLength : undefined);
    if (digits !== input.value) input.value = digits;
  };
  const whole = () => input.value.length === input.maxLength;
  let sent = "";
  clean();
  input.addEventListener(
    "beforeinput",
    (event) => {
      if (event.data && event.inputType === "insertText" && /\D/.test(event.data)) event.preventDefault();
    },
    { signal },
  );
  input.addEventListener(
    "paste",
    (event) => {
      event.preventDefault();
      const digits = event
        .clipboardData!.getData("text")
        .replace(/\D/g, "")
        .slice(0, input.maxLength > 0 ? input.maxLength : undefined);
      if (!digits) return;
      input.value = digits;
      input.dispatchEvent(new Event("input", { bubbles: true }));
    },
    { signal },
  );
  input.addEventListener(
    "input",
    () => {
      clean();
      if (!whole()) {
        sent = "";
        return;
      }
      if (host.dataset.send !== "true" || sent === input.value) return;
      sent = input.value;
      input.form?.requestSubmit();
    },
    { signal },
  );
});
