import { useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { api, errorMessage } from "@/lib/api";

import { PinInput } from "./pin-input";
import { Button } from "./ui/button";
import { Dialog } from "./ui/dialog";
import { Field } from "./ui/field";

export function ChangePinDialog({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const { t } = useTranslation();
  const [current, setCurrent] = useState("");
  const [next, setNext] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const reset = () => {
    setCurrent("");
    setNext("");
    setConfirm("");
    setError(null);
  };

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (next !== confirm) {
      setError(t("setup.pinMismatch"));
      return;
    }
    setBusy(true);
    try {
      await api.usersChangeOwnPin(current, next);
      toast.success(t("pin.changed"));
      reset();
      onOpenChange(false);
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const formId = "change-pin-form";
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => {
        if (!o) reset();
        onOpenChange(o);
      }}
      title={t("topbar.changePin")}
      description={t("setup.pinRules")}
      footer={
        <>
          <Button variant="secondary" onClick={() => onOpenChange(false)}>
            {t("common.cancel")}
          </Button>
          <Button
            type="submit"
            form={formId}
            disabled={busy || next.length < 4 || current.length < 4}
          >
            {t("common.save")}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
        <Field label={t("pin.current")}>
          {(id) => <PinInput id={id} value={current} onValueChange={setCurrent} autoFocus />}
        </Field>
        <Field label={t("pin.new")}>
          {(id) => <PinInput id={id} value={next} onValueChange={setNext} />}
        </Field>
        <Field label={t("pin.confirm")} error={error}>
          {(id, d) => (
            <PinInput
              id={id}
              aria-describedby={d}
              aria-invalid={Boolean(error)}
              value={confirm}
              onValueChange={setConfirm}
            />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
