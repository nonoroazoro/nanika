export interface NativeState
{
    pid: number;
    foregroundPid: number | null;
    acceptedWork: boolean;
    identity: string;
    platform: string;
    webviewVersion: string;
    trayLabels: [string, string];
    windows: Record<string, { focused: boolean; pickerOpen: boolean; title: string; visible: boolean; }>;
}
