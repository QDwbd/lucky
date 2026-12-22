import { Notice } from "@/components/base";
import { isPortable } from "@/services/cmds";
import {
  Options,
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/api/notification";
import { MessageDialogOptions, message } from "@tauri-apps/api/dialog";

let permissionGranted = false;
let permissionRequested = false;
let portable: boolean | null = null;

const checkPermission = async () => {
  if (!permissionGranted) {
    permissionGranted = await isPermissionGranted();
  }

  if (!permissionGranted && !permissionRequested) {
    permissionRequested = true;
    const permission = await requestPermission();
    permissionGranted = permission === "granted";
  }
  return permissionGranted;
};

type NotificationOptions = {
  title: string;
  body?: string;
  type?: NotificationType;
};

export enum NotificationType {
  Success = "success",
  Info = "info",
  Error = "error",
}

export const useNotification = async ({
  title,
  body,
  type = NotificationType.Info,
}: NotificationOptions) => {
  if (!title) {
    throw new Error("missing message argument!");
  }
  let granted = false;
  try {
    if (portable === null) {
      portable = await isPortable();
    }
    granted = portable || (await checkPermission());
  } catch {
    portable = true;
  }
  if (portable || !granted) {
    Notice[type](`${title} ${body ? `: ${body}` : ""}`);
    return;
  }
  const options: Options = {
    title: title,
  };
  if (body) options.body = body;
  sendNotification(options);
};

export const useMessage = async (
  value: string,
  options?: string | MessageDialogOptions | undefined,
) => {
  try {
    await message(value, options);
  } catch {}
};
