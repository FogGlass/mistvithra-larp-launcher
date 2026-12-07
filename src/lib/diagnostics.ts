import type { Lang } from "../i18n";
import type { RunRecord } from "../types";

export interface Diagnosis {
  severity: "ok" | "warn" | "error";
  title: string;
  meaning: string;
  steps: string[];
}

interface CodeEntry {
  codes: number[];
  hex: string;
  severity: "ok" | "warn" | "error";
  zh: { title: string; meaning: string; steps: string[] };
  en: { title: string; meaning: string; steps: string[] };
}

/**
 * Exit-code knowledge base, taken from docs/troubleshooting-and-crashes.md of
 * larpcity/larp. Numbers are the ones the document lists verbatim.
 */
const CODES: CodeEntry[] = [
  {
    codes: [0],
    hex: "0x00000000",
    severity: "ok",
    zh: {
      title: "正常退出",
      meaning: "游戏进程以 0 结束，没有检测到崩溃。",
      steps: [],
    },
    en: {
      title: "Exited normally",
      meaning: "The game process ended with 0; no crash was detected.",
      steps: [],
    },
  },
  {
    codes: [-1],
    hex: "0xFFFFFFFF",
    severity: "warn",
    zh: {
      title: "进程异常结束（没有正常退出码）",
      meaning:
        "进程被强制结束（任务管理器、启动器退出时被杀），或在启动阶段就失败了，LARPCITY 没有返回正常退出码。",
      steps: [
        "查看 play.log 末尾的错误信息，确认是启动失败还是中途被结束。",
        "如果刚启动就结束：确认 bin\\shader-replace 存在，且游戏目录里能读到 game_scarlett_master.exe。",
        "如果是你手动结束的游戏，这条记录可以忽略。",
      ],
    },
    en: {
      title: "Process ended without a normal exit code",
      meaning:
        "The process was killed (Task Manager, launcher shutdown) or failed during startup, so LARPCITY never returned a normal exit code.",
      steps: [
        "Read the end of play.log to tell a startup failure from a killed run.",
        "If it ended immediately: check that bin\\shader-replace exists and the game folder has game_scarlett_master.exe.",
        "If you closed the game yourself, this record can be ignored.",
      ],
    },
  },
  {
    codes: [-2005270523],
    hex: "0x887A0005",
    severity: "error",
    zh: {
      title: "显卡设备被移除（DXGI_ERROR_DEVICE_REMOVED）",
      meaning:
        "GPU 挂起或驱动重置。NVIDIA 上最常见的原因是驱动默认的 512 MiB 着色器堆被射线追踪/计算管线填满。",
      steps: [
        "NVIDIA：在概览页把着色器堆设为 2048 MiB（8–10 GB 显存用 1024）。",
        "在 BIOS 中开启 Resizable BAR，并在 Windows 中开启硬件加速 GPU 计划（HAGS）。",
        "低显存显卡改用 Xbox Series S 预设，并把流式显存预算调到 2500 或更低。",
        "AMD：先删除 Larp\\cache 再启动，避免旧的 DXIL 再次喂给 amdxc64 编译器。",
      ],
    },
    en: {
      title: "GPU device removed (DXGI_ERROR_DEVICE_REMOVED)",
      meaning:
        "The GPU hung or the driver reset. On NVIDIA the usual cause is the driver's 512 MiB shader heap filling up with ray-tracing and compute pipelines.",
      steps: [
        "NVIDIA: set the shader heap to 2048 MiB on the overview page (1024 for 8–10 GB cards).",
        "Enable Resizable BAR in the BIOS and Hardware-accelerated GPU scheduling in Windows.",
        "On low-VRAM cards use the Xbox Series S preset and a stream budget of 2500 or lower.",
        "AMD: delete Larp\\cache before launching so old DXIL never reaches the amdxc64 compiler again.",
      ],
    },
  },
  {
    codes: [-1073741819],
    hex: "0xC0000005",
    severity: "error",
    zh: {
      title: "访问冲突（0xC0000005）",
      meaning:
        "最常见于 AMD RX 9060 XT / 9070 / 9070 XT 上的 amdxc64.dll 着色器编译器崩溃。",
      steps: [
        "把 Larp\\bin\\larp.exe 更新到最新版本。",
        "删除整个 Larp\\cache 目录（必须，否则旧缓存仍会被送进编译器）。",
        "改用 Xbox Series S 预设启动。",
        "如果某个新着色器仍然崩溃，可用 LARP_LEAVE_OUT 跳过它的哈希。",
      ],
    },
    en: {
      title: "Access violation (0xC0000005)",
      meaning:
        "Most often an amdxc64.dll shader compiler crash on AMD RX 9060 XT / 9070 / 9070 XT.",
      steps: [
        "Update Larp\\bin\\larp.exe to the latest release.",
        "Delete the whole Larp\\cache folder (required, otherwise the old cache is fed to the compiler again).",
        "Launch with the Xbox Series S preset.",
        "If one shader still faults, skip its hash with LARP_LEAVE_OUT.",
      ],
    },
  },
  {
    codes: [-1073740791],
    hex: "0xC0000409",
    severity: "error",
    zh: {
      title: "主动中止：WaterTarget 没有宿主副本",
      meaning:
        "LARPCITY 无法为 WaterTarget 分配宿主侧的 D3D12 纹理/回读副本。多数情况是游戏被核显接管，或显存不足。",
      steps: [
        "Windows 设置 → 系统 → 显示 → 图形：把 Larp\\bin\\larp.exe 设为“高性能”。",
        "6–8 GB 显卡改用 series-s，并把 options.ini 的 stream_budget 调到 2500 或 2000。",
        "关闭浏览器、Wallpaper Engine 等占用显存的后台程序。",
        "检查页面文件：改为“系统管理的大小”，或至少为物理内存的 2 倍。",
      ],
    },
    en: {
      title: "Intentional abort: WaterTarget has no host copy",
      meaning:
        "LARPCITY could not allocate the host D3D12 texture/readback copy for WaterTarget — usually the iGPU took over, or VRAM ran out.",
      steps: [
        "Windows Settings → System → Display → Graphics: set Larp\\bin\\larp.exe to “High performance”.",
        "On 6–8 GB cards use series-s and set options.ini's stream_budget to 2500 or 2000.",
        "Close background apps that hold VRAM, such as browsers and Wallpaper Engine.",
        "Check the page file: use “System managed size”, or at least twice your physical RAM.",
      ],
    },
  },
  {
    codes: [-2147483645],
    hex: "0x80000003",
    severity: "error",
    zh: {
      title: "引擎断点 / 断言失败",
      meaning:
        "游戏内部触发 int3 断言。具体原因要看 Larp\\data\\7952987A\\crashes.log 里 #0 的 +0x... 偏移。",
      steps: [
        "查看下方的崩溃偏移，与本页“常见偏移”表对照。",
        "最常见：游戏目录缺少 data\\ttdb\\graphics\\ttdb_graphics.ttpf（34,411,776 字节）。",
        "改过分辨率：删除 settings.ini 里的 resolution 一行，回到控制台默认输出。",
      ],
    },
    en: {
      title: "Engine breakpoint / assertion",
      meaning:
        "The title hit an int3 assertion. The reason is the +0x... offset of #0 in Larp\\data\\7952987A\\crashes.log.",
      steps: [
        "Read the crash offset below and match it against the table on this page.",
        "Most common: the game folder lacks data\\ttdb\\graphics\\ttdb_graphics.ttpf (34,411,776 bytes).",
        "If you changed the resolution, delete the resolution line in settings.ini to return to the console default.",
      ],
    },
  },
];

interface OffsetEntry {
  offsets: string[];
  zh: { title: string; meaning: string; fix: string };
  en: { title: string; meaning: string; fix: string };
}

/** Crash offsets documented in section 3 of the troubleshooting guide. */
export const OFFSETS: OffsetEntry[] = [
  {
    offsets: ["0x3e42541"],
    zh: {
      title: "标题画面几秒后崩溃",
      meaning: "游戏目录缺少 data\\ttdb\\graphics\\ttdb_graphics.ttpf（34,411,776 字节）。",
      fix: "补齐该文件，并确认 game-dir.txt / 游戏目录指向完整的游戏文件夹。",
    },
    en: {
      title: "Crashes seconds after the title screen",
      meaning: "The game folder lacks data\\ttdb\\graphics\\ttdb_graphics.ttpf (34,411,776 bytes).",
      fix: "Restore that file and make sure the game folder points at a complete copy.",
    },
  },
  {
    offsets: ["0x247af2d"],
    zh: {
      title: "改分辨率后启动即崩溃（System Init, Frame 0）",
      meaning: "自定义分辨率触发了 UI 渲染目标池断言。",
      fix: "删除 settings.ini 的 resolution，或改用受支持的分辨率（2560x1440、1920x1080、1664x936、1280x720）。",
    },
    en: {
      title: "Crashes at startup after changing resolution",
      meaning: "A custom resolution tripped the UI render-target pool assertion.",
      fix: "Remove resolution from settings.ini, or use a supported one (2560x1440, 1920x1080, 1664x936, 1280x720).",
    },
  },
  {
    offsets: ["0x2219650"],
    zh: {
      title: "Series S 开机画面崩溃",
      meaning: "Series S 模式不支持原生 1920x1080 DLAA（upscaler_scale = 1.0）。",
      fix: "把 settings.ini 的 upscaler_scale 改为 quality（0.67）或 performance（0.5），或改用 Series X。",
    },
    en: {
      title: "Crashes during boot screens on Series S",
      meaning: "Series S mode does not support native 1920x1080 DLAA (upscaler_scale = 1.0).",
      fix: "Set upscaler_scale to quality (0.67) or performance (0.5) in settings.ini, or use Series X.",
    },
  },
  {
    offsets: ["0x2237178", "0x2237320"],
    zh: {
      title: "启动 1 秒内崩溃（System Init, Frame 0）",
      meaning: "包挂载失败：appdata0.rpf 缺失、损坏、被改名，或游戏 exe 与 .rpf 不在同一层。",
      fix: "确认 game_scarlett_master.exe 与 appdata0.rpf 在同一目录，然后重新运行 configure.cmd。",
    },
    en: {
      title: "Crashes within one second of startup",
      meaning: "Package mount failed: appdata0.rpf is missing, corrupt or renamed, or the exe is one folder above the .rpf files.",
      fix: "Keep game_scarlett_master.exe in the same folder as appdata0.rpf, then run configure.cmd again.",
    },
  },
  {
    offsets: ["0x1ce6e13", "0x29defb1"],
    zh: {
      title: "开机或加载 1–4 分钟后崩溃",
      meaning: "截断或被零填充的 .rpf 文件（常见于 levels.rpf 或 pack\\story000_restofworld）。",
      fix: "重新校验并复制损坏的 .rpf 文件。",
    },
    en: {
      title: "Crashes during boot or 1–4 minutes into loading",
      meaning: "Truncated or zero-filled .rpf files, often levels.rpf or pack\\story000_restofworld.",
      fix: "Re-verify and re-copy the damaged .rpf files.",
    },
  },
  {
    offsets: ["0x4dcbc9d"],
    zh: {
      title: "启动约 15 秒后崩溃（Frame 82）",
      meaning: "默认播放设备无法建立空间音频，游戏音频线程死锁。",
      fix: "在“声音设置 → 你的设备 → 空间音效”里先设一次 Windows Sonic，再改回关闭，让游戏初始化成功。",
    },
    en: {
      title: "Crashes about 15 seconds in (Frame 82)",
      meaning: "The default playback device could not set up spatial audio and the audio thread deadlocked.",
      fix: "Set Spatial sound to Windows Sonic once for that device, then turn it back off.",
    },
  },
  {
    offsets: ["0x2215c35", "0x23cf683"],
    zh: {
      title: "卡住 30 秒后被看门狗终止",
      meaning: "主循环停顿（多为首次着色器编译或磁盘 I/O）。",
      fix: "直接重新启动即可，已编译的管线会保留；可设 LARP_TITLE_WATCHDOG=0 让看门狗不再终止。",
    },
    en: {
      title: "Frozen for 30 seconds, then killed by the watchdog",
      meaning: "The main loop stalled, usually during first-time shader compilation or disk I/O.",
      fix: "Just launch again; compiled pipelines are kept. LARP_TITLE_WATCHDOG=0 stops the watchdog ending the run.",
    },
  },
];

function findCode(code: number): CodeEntry | undefined {
  return CODES.find((entry) => entry.codes.includes(code));
}

export function offsetEntry(offset: string): OffsetEntry | undefined {
  if (!offset) return undefined;
  const normalized = offset.toLowerCase();
  return OFFSETS.find((entry) => entry.offsets.some((value) => value.toLowerCase() === normalized));
}

/** Builds the advice block for a finished run. */
export function diagnose(run: RunRecord | null, lang: Lang): Diagnosis {
  const zh = lang === "zh-CN";
  if (!run) {
    return {
      severity: "warn",
      title: zh ? "还没有运行记录" : "No run recorded yet",
      meaning: zh ? "启动一次游戏后这里会显示退出码与建议。" : "Launch the game once and the exit code and advice appear here.",
      steps: [],
    };
  }
  if (run.closedEarly) {
    return {
      severity: "warn",
      title: zh ? "启动器已提前关闭" : "Launcher closed early",
      meaning: zh
        ? "启动器在游戏启动后立即退出，退出码由后台监视进程补记；下次打开启动器即可看到。"
        : "The launcher exited right after launching; a detached watcher records the exit code, which appears next time.",
      steps: [],
    };
  }
  const entry = findCode(run.exitCode);
  const text = entry ? (zh ? entry.zh : entry.en) : null;
  const offset = offsetEntry(run.crashOffset);
  const steps = text ? [...text.steps] : [];
  if (offset) {
    const detail = zh ? offset.zh : offset.en;
    steps.unshift(`${detail.title} — ${detail.fix}`);
  }
  if (!entry) {
    return {
      severity: "error",
      title: zh ? `未知退出码 ${run.exitCode}` : `Unknown exit code ${run.exitCode}`,
      meaning: zh
        ? "该退出码不在 LARPCITY 文档的常见列表里，请打包日志后反馈。"
        : "This code is not in LARPCITY's documented list; bundle the logs and report it.",
      steps: [],
    };
  }
  return {
    severity: entry.severity,
    title: text?.title ?? "",
    meaning: text?.meaning ?? "",
    steps,
  };
}

/** The compact table shown under the diagnosis. */
export function codeTable(lang: Lang): { code: string; hex: string; meaning: string }[] {
  const zh = lang === "zh-CN";
  return [
    { code: "-2005270523", hex: "0x887A0005", meaning: zh ? "显卡设备被移除" : "GPU device removed" },
    { code: "-1073741819", hex: "0xC0000005", meaning: zh ? "访问冲突 / AMD 着色器编译器崩溃" : "Access violation / AMD shader compiler crash" },
    { code: "-1073740791", hex: "0xC0000409", meaning: zh ? "WaterTarget 主动中止" : "WaterTarget abort" },
    { code: "-2147483645", hex: "0x80000003", meaning: zh ? "引擎断点（看崩溃偏移）" : "Engine breakpoint (see offset)" },
    { code: "-1", hex: "0xFFFFFFFF", meaning: zh ? "进程被强制结束或启动失败" : "Process killed or launch failed" },
  ];
}
