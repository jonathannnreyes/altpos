import {
  Ellipsis,
  KeyRound,
  Lock,
  LockOpen,
  Pencil,
  UserCheck,
  UserPlus,
  Users,
  UserX,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import type { SyntheticEvent } from "react";
import { useTranslation } from "react-i18next";
import { toast } from "sonner";

import { useUser } from "@/app/AuthProvider";
import { DataTable } from "@/components/data-table";
import type { Column } from "@/components/data-table";
import { PinInput } from "@/components/pin-input";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { ConfirmDialog } from "@/components/ui/confirm-dialog";
import { Dialog } from "@/components/ui/dialog";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from "@/components/ui/dropdown-menu";
import { Field, Input, Select } from "@/components/ui/field";
import { RoleBadge, UserAvatar } from "@/components/user-avatar";
import { api, errorMessage, ROLE_RANK } from "@/lib/api";
import type { Role, SessionUser, UserSummary } from "@/lib/api";
import { formatDateTime } from "@/lib/format";

const ROLES: Role[] = ["cashier", "manager", "owner"];

/** Mirrors the Rust rule (users::can_manage) so we only show allowed actions. */
function canManage(actor: SessionUser, role: Role): boolean {
  if (ROLE_RANK[actor.role] < ROLE_RANK.manager) return false;
  return role === "cashier" || actor.role === "owner";
}

type StatusFilter = "all" | "active" | "disabled" | "locked";

export function UsersPage() {
  const { t } = useTranslation();
  const actor = useUser();
  const [rows, setRows] = useState<UserSummary[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [roleFilter, setRoleFilter] = useState<Role | "all">("all");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [editing, setEditing] = useState<UserSummary | "new" | null>(null);
  const [resetting, setResetting] = useState<UserSummary | null>(null);
  const [toggling, setToggling] = useState<UserSummary | null>(null);

  const load = useCallback(async () => {
    setError(null);
    try {
      setRows(await api.usersList());
    } catch (e) {
      setRows([]);
      setError(errorMessage(e));
    }
  }, []);

  useEffect(() => {
    let cancelled = false;
    api.usersList().then(
      (r) => {
        if (!cancelled) setRows(r);
      },
      (e: unknown) => {
        if (cancelled) return;
        setRows([]);
        setError(errorMessage(e));
      },
    );
    return () => {
      cancelled = true;
    };
  }, []);

  const filtered = useMemo(
    () =>
      rows?.filter((u) => {
        if (roleFilter !== "all" && u.role !== roleFilter) return false;
        if (statusFilter === "active") return u.isActive;
        if (statusFilter === "disabled") return !u.isActive;
        if (statusFilter === "locked") return u.isLocked;
        return true;
      }) ?? null,
    [rows, roleFilter, statusFilter],
  );

  const unlock = async (u: UserSummary) => {
    try {
      await api.usersUnlock(u.id);
      toast.success(t("users.unlocked", { name: u.fullName }));
      await load();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const toggleActive = async (u: UserSummary) => {
    try {
      await api.usersUpdate(u.id, { fullName: u.fullName, role: u.role, isActive: !u.isActive });
      toast.success(t(u.isActive ? "users.disabled" : "users.enabled", { name: u.fullName }));
      await load();
    } catch (e) {
      toast.error(errorMessage(e));
    }
  };

  const columns: Column<UserSummary>[] = [
    {
      id: "name",
      header: t("users.name"),
      sortValue: (u) => u.fullName,
      cell: (u) => (
        <div className="flex items-center gap-3">
          <UserAvatar name={u.fullName} size="sm" />
          <div className="flex min-w-0 flex-col">
            <span className="truncate font-medium">
              {u.fullName}
              {u.id === actor.id && (
                <span className="ml-1.5 text-xs font-normal text-muted-foreground">
                  ({t("users.you")})
                </span>
              )}
            </span>
            <span className="text-xs text-muted-foreground">@{u.username}</span>
          </div>
        </div>
      ),
    },
    {
      id: "role",
      header: t("users.role"),
      sortValue: (u) => ROLE_RANK[u.role],
      cell: (u) => <RoleBadge role={u.role} />,
    },
    {
      id: "status",
      header: t("users.status"),
      sortValue: (u) => (u.isLocked ? 0 : u.isActive ? 1 : 2),
      cell: (u) =>
        !u.isActive ? (
          <Badge tone="neutral">{t("users.statusDisabled")}</Badge>
        ) : u.isLocked ? (
          <Badge tone="danger">
            <Lock /> {t("users.statusLocked")}
          </Badge>
        ) : (
          <Badge tone="success">{t("users.statusActive")}</Badge>
        ),
    },
    {
      id: "lastLogin",
      header: t("users.lastLogin"),
      sortValue: (u) => u.lastLoginAt ?? "",
      className: "max-lg:hidden",
      cell: (u) => (
        <span className="text-muted-foreground">
          {u.lastLoginAt ? formatDateTime(u.lastLoginAt) : t("users.never")}
        </span>
      ),
    },
    {
      id: "actions",
      header: "",
      align: "right",
      cell: (u) => {
        if (!canManage(actor, u.role)) return null;
        const self = u.id === actor.id;
        return (
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button
                variant="ghost"
                size="icon"
                aria-label={t("users.actionsFor", { name: u.fullName })}
              >
                <Ellipsis />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem onSelect={() => setEditing(u)}>
                <Pencil /> {t("users.edit")}
              </DropdownMenuItem>
              {!self && (
                <DropdownMenuItem onSelect={() => setResetting(u)}>
                  <KeyRound /> {t("users.resetPin")}
                </DropdownMenuItem>
              )}
              {u.isLocked && (
                <DropdownMenuItem onSelect={() => void unlock(u)}>
                  <LockOpen /> {t("users.unlock")}
                </DropdownMenuItem>
              )}
              {!self && (
                <DropdownMenuItem onSelect={() => setToggling(u)} destructive={u.isActive}>
                  {u.isActive ? <UserX /> : <UserCheck />}
                  {u.isActive ? t("users.disable") : t("users.enable")}
                </DropdownMenuItem>
              )}
            </DropdownMenuContent>
          </DropdownMenu>
        );
      },
    },
  ];

  return (
    <div className="mx-auto flex max-w-6xl flex-col gap-4 p-6">
      <div className="flex flex-col gap-1">
        <h2 className="text-xl font-semibold tracking-tight">{t("users.title")}</h2>
        <p className="text-sm text-muted-foreground">
          {actor.role === "owner" ? t("users.introOwner") : t("users.introManager")}
        </p>
      </div>

      <DataTable
        rows={filtered}
        columns={columns}
        rowKey={(u) => u.id}
        searchText={(u) => `${u.fullName} ${u.username}`}
        searchPlaceholder={t("users.search")}
        error={error}
        onRetry={() => void load()}
        initialSort={{ id: "name", dir: "asc" }}
        rowClassName={(u) => (u.isActive ? undefined : "opacity-60")}
        empty={{
          icon: Users,
          title: t("users.emptyTitle"),
          description: t("users.emptyBody"),
        }}
        toolbar={
          <>
            <Select
              aria-label={t("users.role")}
              className="w-40"
              value={roleFilter}
              onChange={(e) => setRoleFilter(e.target.value as Role | "all")}
            >
              <option value="all">{t("users.allRoles")}</option>
              {ROLES.map((r) => (
                <option key={r} value={r}>
                  {t(`roles.${r}`)}
                </option>
              ))}
            </Select>
            <Select
              aria-label={t("users.status")}
              className="w-40"
              value={statusFilter}
              onChange={(e) => setStatusFilter(e.target.value as StatusFilter)}
            >
              <option value="all">{t("users.allStatuses")}</option>
              <option value="active">{t("users.statusActive")}</option>
              <option value="locked">{t("users.statusLocked")}</option>
              <option value="disabled">{t("users.statusDisabled")}</option>
            </Select>
            <Button onClick={() => setEditing("new")}>
              <UserPlus /> {t("users.add")}
            </Button>
          </>
        }
      />

      {editing && (
        <UserFormDialog
          actor={actor}
          user={editing === "new" ? null : editing}
          onClose={() => setEditing(null)}
          onSaved={() => {
            setEditing(null);
            void load();
          }}
        />
      )}
      {resetting && (
        <ResetPinDialog
          user={resetting}
          onClose={() => setResetting(null)}
          onSaved={() => void load()}
        />
      )}
      <ConfirmDialog
        open={toggling !== null}
        onOpenChange={(o) => {
          if (!o) setToggling(null);
        }}
        title={
          toggling?.isActive
            ? t("users.disableTitle", { name: toggling.fullName })
            : t("users.enableTitle", { name: toggling?.fullName ?? "" })
        }
        description={toggling?.isActive ? t("users.disableBody") : undefined}
        confirmLabel={toggling?.isActive ? t("users.disable") : t("users.enable")}
        destructive={toggling?.isActive}
        onConfirm={() => {
          if (toggling) void toggleActive(toggling);
        }}
      />
    </div>
  );
}

function UserFormDialog({
  actor,
  user,
  onClose,
  onSaved,
}: {
  actor: SessionUser;
  user: UserSummary | null;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [fullName, setFullName] = useState(user?.fullName ?? "");
  const [username, setUsername] = useState(user?.username ?? "");
  const [role, setRole] = useState<Role>(user?.role ?? "cashier");
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const isSelf = user?.id === actor.id;
  const allowedRoles = ROLES.filter((r) => canManage(actor, r));

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (!user && pin !== confirm) {
      setError(t("setup.pinMismatch"));
      return;
    }
    setBusy(true);
    setError(null);
    try {
      if (user) {
        await api.usersUpdate(user.id, { fullName, role, isActive: user.isActive });
        toast.success(t("users.saved", { name: fullName }));
      } else {
        await api.usersCreate({ fullName, username, role, pin });
        toast.success(t("users.created", { name: fullName }));
      }
      onSaved();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const formId = "user-form";
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={user ? t("users.editTitle") : t("users.addTitle")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy}>
            {user ? t("common.save") : t("users.add")}
          </Button>
        </>
      }
    >
      <form id={formId} className="flex flex-col gap-4" onSubmit={(e) => void submit(e)}>
        <Field label={t("users.name")}>
          {(id) => (
            <Input
              id={id}
              value={fullName}
              onChange={(e) => setFullName(e.target.value)}
              autoFocus
            />
          )}
        </Field>
        <Field
          label={t("users.username")}
          hint={user ? t("users.usernameFixed") : t("users.usernameHint")}
        >
          {(id, d) => (
            <Input
              id={id}
              aria-describedby={d}
              value={username}
              disabled={Boolean(user)}
              onChange={(e) => setUsername(e.target.value.toLowerCase())}
              autoCapitalize="none"
              spellCheck={false}
            />
          )}
        </Field>
        <Field
          label={t("users.role")}
          hint={isSelf ? t("users.ownRoleFixed") : t(`roles.${role}Hint`)}
        >
          {(id, d) => (
            <Select
              id={id}
              aria-describedby={d}
              value={role}
              disabled={isSelf}
              onChange={(e) => setRole(e.target.value as Role)}
            >
              {(isSelf ? [role] : allowedRoles).map((r) => (
                <option key={r} value={r}>
                  {t(`roles.${r}`)}
                </option>
              ))}
            </Select>
          )}
        </Field>
        {!user && (
          <div className="grid grid-cols-2 gap-3">
            <Field label={t("pin.label")} hint={t("setup.pinRules")}>
              {(id, d) => (
                <PinInput id={id} aria-describedby={d} value={pin} onValueChange={setPin} />
              )}
            </Field>
            <Field label={t("pin.confirm")}>
              {(id) => <PinInput id={id} value={confirm} onValueChange={setConfirm} />}
            </Field>
          </div>
        )}
        {error && (
          <p className="text-sm text-danger-soft-foreground" role="alert">
            {error}
          </p>
        )}
      </form>
    </Dialog>
  );
}

function ResetPinDialog({
  user,
  onClose,
  onSaved,
}: {
  user: UserSummary;
  onClose: () => void;
  onSaved: () => void;
}) {
  const { t } = useTranslation();
  const [pin, setPin] = useState("");
  const [confirm, setConfirm] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const submit = async (e: SyntheticEvent) => {
    e.preventDefault();
    if (pin !== confirm) {
      setError(t("setup.pinMismatch"));
      return;
    }
    setBusy(true);
    try {
      await api.usersResetPin(user.id, pin);
      toast.success(t("users.pinReset", { name: user.fullName }));
      onSaved();
      onClose();
    } catch (err) {
      setError(errorMessage(err));
    } finally {
      setBusy(false);
    }
  };

  const formId = "reset-pin-form";
  return (
    <Dialog
      open
      onOpenChange={(o) => {
        if (!o) onClose();
      }}
      title={t("users.resetPinTitle", { name: user.fullName })}
      description={t("users.resetPinBody")}
      footer={
        <>
          <Button variant="secondary" onClick={onClose}>
            {t("common.cancel")}
          </Button>
          <Button type="submit" form={formId} disabled={busy || pin.length < 4}>
            {t("users.resetPin")}
          </Button>
        </>
      }
    >
      <form id={formId} className="grid grid-cols-2 gap-3" onSubmit={(e) => void submit(e)}>
        <Field label={t("pin.new")} hint={t("setup.pinRules")}>
          {(id, d) => (
            <PinInput id={id} aria-describedby={d} value={pin} onValueChange={setPin} autoFocus />
          )}
        </Field>
        <Field label={t("pin.confirm")} error={error}>
          {(id, d) => (
            <PinInput id={id} aria-describedby={d} value={confirm} onValueChange={setConfirm} />
          )}
        </Field>
      </form>
    </Dialog>
  );
}
