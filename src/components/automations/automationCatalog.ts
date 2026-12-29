import type {
  Automation,
  AutomationLane,
  AutomationNode,
  AutomationNodeType,
  AutomationTriggerType,
  UpsertAutomationInput,
} from "../../types";

export const LANE_META: Record<
  AutomationLane,
  { short: string; label: string; color: string; bg: string; border: string }
> = {
  native_local: {
    short: "LOCAL",
    label: "Native Local Lane (Parallel · Zero AI)",
    color: "#34D399",
    bg: "rgba(16, 185, 129, 0.14)",
    border: "rgba(16, 185, 129, 0.35)",
  },
  local_gpu: {
    short: "LOCAL AI",
    label: "Local AI Lane (Serialized GPU/CPU · Concurrency=1)",
    color: "#22D3EE",
    bg: "rgba(6, 182, 212, 0.15)",
    border: "rgba(6, 182, 212, 0.38)",
  },
  external_cloud: {
    short: "CLOUD / MCP",
    label: "External / Cloud & Remote MCP Lane (Async Pool)",
    color: "#C084FC",
    bg: "rgba(168, 85, 247, 0.15)",
    border: "rgba(168, 85, 247, 0.38)",
  },
};

export function getNodeLane(nodeType: string): AutomationLane {
  if (
    nodeType === "local_ai_prompt" ||
    nodeType === "analyze_video" ||
    nodeType === "generate_social_pack"
  ) {
    return "local_gpu";
  }
  if (
    nodeType === "http_request" ||
    nodeType === "scrape_url" ||
    nodeType === "run_trend_pulse" ||
    nodeType === "mcp_tool" ||
    nodeType === "cloud_ai_prompt"
  ) {
    return "external_cloud";
  }
  return "native_local";
}

export function isWorkflowHybridExternal(auto: Automation): boolean {
  if (String(auto.trigger?.type ?? "") === "webhook") return true;
  return auto.nodes.some(
    (n) => getNodeLane(n.node_type) === "external_cloud" || Boolean(n.config?.cloud_fallback)
  );
}

export interface TriggerMeta {
  type: AutomationTriggerType;
  label: string;
  shortLabel: string;
  description: string;
  color: string;
  defaultConfig: Record<string, unknown>;
  sampleVars: string[];
}

export interface NodeMeta {
  type: AutomationNodeType;
  label: string;
  lane: AutomationLane;
  category: "Pulse Productivity" | "AI & MCP" | "Workspace & OS" | "Flow & Safety";
  description: string;
  color: string;
  defaultConfig: Record<string, unknown>;
}

export const TRIGGER_CATALOG: TriggerMeta[] = [
  {
    type: "manual",
    label: "Manual / Global Hotkey",
    shortLabel: "Manual",
    description: "Run from Automations, Ctrl+K Command Palette, Float Bar, or an OS-wide global shortcut.",
    color: "#6366F1",
    defaultConfig: { type: "manual", hotkey: "" },
    sampleVars: ["{{trigger.source}}", "{{now.date}}", "{{now.time}}"],
  },
  {
    type: "schedule",
    label: "Schedule / Cron",
    shortLabel: "Cron",
    description: "Fire on an interval, daily time, weekly schedule, or standard 5-field cron expression.",
    color: "#8B5CF6",
    defaultConfig: { type: "schedule", mode: "cron", cron: "30 8 * * *", interval_mins: 60, daily_hhmm: "08:30", weekday: 1 },
    sampleVars: ["{{trigger.fired_at}}", "{{trigger.date}}", "{{now.time}}"],
  },
  {
    type: "pulse_event",
    label: "Pulse Event Bus",
    shortLabel: "Event",
    description: "React live to Tasks, Focus Timer, Focus Shield, Storyboards, or Caption Vault changes.",
    color: "#10B981",
    defaultConfig: { type: "pulse_event", event: "task_created", tag_filter: "" },
    sampleVars: ["{{trigger.title}}", "{{trigger.task_id}}", "{{trigger.horizon}}", "{{trigger.board_id}}"],
  },
  {
    type: "folder_watch",
    label: "OS Folder Watcher",
    shortLabel: "Folder",
    description: "Native Win32 watcher for new files (.mp4, .png, .wav, .md) dropped into a local directory.",
    color: "#06B6D4",
    defaultConfig: { type: "folder_watch", path: "~/Downloads", extensions: "mp4,png,jpg,wav", recursive: false },
    sampleVars: ["{{trigger.file_path}}", "{{trigger.file_name}}", "{{trigger.extension}}", "{{trigger.directory}}"],
  },
  {
    type: "clipboard_pattern",
    label: "Clipboard Pattern",
    shortLabel: "Clipboard",
    description: "Trigger whenever copied text matches a social URL, custom regex, or copied screenshot.",
    color: "#EC4899",
    defaultConfig: {
      type: "clipboard_pattern",
      preset: "social_url",
      pattern: "https?://(www\\.)?(tiktok\\.com|instagram\\.com|x\\.com|twitter\\.com|youtube\\.com|youtu\\.be)/\\S+",
      media_kind: "any",
    },
    sampleVars: ["{{trigger.content}}", "{{trigger.kind}}", "{{trigger.file_path}}"],
  },
  {
    type: "webhook",
    label: "Local HTTP Webhook",
    shortLabel: "Webhook",
    description: "Authenticated POST endpoint on 127.0.0.1:41937/webhook/<id> for external scripts & bots.",
    color: "#F59E0B",
    defaultConfig: { type: "webhook", secret: "pls_secret_token_01" },
    sampleVars: ["{{trigger.title}}", "{{trigger.notes}}", "{{trigger.body}}"],
  },
  {
    type: "mcp_trigger",
    label: "MCP / External AI Trigger",
    shortLabel: "MCP / AI",
    description: "Invoke directly from Local GPU AI Studio or external MCP hosts (Claude, Cursor, Antigravity).",
    color: "#38BDF8",
    defaultConfig: { type: "mcp_trigger" },
    sampleVars: ["{{trigger.source}}", "{{trigger.input}}", "{{now.date}}"],
  },
];

export const PULSE_EVENT_OPTIONS = [
  { id: "task_created", label: "Task Created" },
  { id: "task_completed", label: "Task Completed" },
  { id: "task_overdue", label: "Overdue Tasks Detected" },
  { id: "task_tagged", label: "Task Tagged" },
  { id: "focus_timer_started", label: "Focus Timer Started" },
  { id: "focus_timer_finished", label: "Focus Timer Finished" },
  { id: "focus_shield_toggled", label: "Focus Shield Toggled" },
  { id: "storyboard_created", label: "Storyboard Created" },
  { id: "storyboard_updated", label: "Storyboard Card Added" },
  { id: "video_dropped", label: "Video Dropped in Studio" },
  { id: "caption_draft_added", label: "Caption Vault Entry Added" },
  { id: "clipboard_captured", label: "Any Clipboard Capture" },
];

export const BUILTIN_PULSE_TOOLS = [
  "pulse_list_tasks",
  "pulse_create_task",
  "pulse_create_schedule",
  "pulse_complete_task",
  "pulse_update_task",
  "pulse_reschedule_overdue",
  "pulse_list_notes",
  "pulse_create_note",
  "pulse_list_goals",
  "pulse_create_goal",
  "pulse_get_analytics",
  "pulse_search",
  "pulse_list_storyboards",
  "pulse_generate_storyboard",
  "pulse_create_storyboard_card",
  "pulse_sync_storyboard_tasks",
  "pulse_run_storyboard",
  "pulse_analyze_video",
  "pulse_list_video_analyses",
  "pulse_list_drafts",
  "pulse_create_content_draft",
  "pulse_list_clipboard",
  "pulse_control_focus",
  "pulse_switch_workspace",
  "pulse_list_automations",
  "pulse_run_automation",
];

export const NODE_CATALOG: NodeMeta[] = [
  {
    type: "create_task",
    label: "Create Task",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Create a structured or natural-language task in Pulse SQLite.",
    color: "#6366F1",
    defaultConfig: {
      title: "Follow up on {{trigger.title}}",
      horizon: "today",
      priority: 2,
      effort_mins: 20,
      tags: ["automated"],
      notes_md: "",
    },
  },
  {
    type: "create_note",
    label: "Create Scratchpad Note",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Save a Markdown note directly into Pulse Scratchpad.",
    color: "#818CF8",
    defaultConfig: {
      title: "Workflow Note ({{now.date}})",
      content_md: "{{steps.step_1.output}}",
      pinned: false,
    },
  },
  {
    type: "create_caption_draft",
    label: "Add Caption Vault Draft",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Save a hook, caption, and hashtag set to Content Drafts.",
    color: "#EC4899",
    defaultConfig: {
      title: "Draft — {{now.date}}",
      platform: "tiktok",
      hook: "",
      caption: "{{trigger.content}}",
      hashtags: ["#creator"],
    },
  },
  {
    type: "add_storyboard_card",
    label: "Add Storyboard Card",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Drop a script, note, or ingested local media file onto a Storyboard.",
    color: "#A855F7",
    defaultConfig: {
      board_id: "",
      card_type: "auto",
      title: "{{trigger.file_name}}",
      file_path: "{{trigger.file_path}}",
      body: "",
      duration_secs: 4,
    },
  },
  {
    type: "pulse_tool",
    label: "Call Pulse Built-in Tool",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Run any of Pulse's 48 internal tools (tasks, schedules, analytics, OKRs, storyboards, video AI, socials).",
    color: "#4F46E5",
    defaultConfig: {
      tool_name: "pulse_list_tasks",
      arguments: { include_done: false },
    },
  },
  {
    type: "local_ai_prompt",
    label: "Local AI Prompt",
    lane: "local_gpu",
    category: "AI & MCP",
    description: "Serialized local GPU/CPU model lane (4B–70B+ GGUF) with pre-flight VRAM check, strict JSON schema, scoped tools & fast inference defaults.",
    color: "#06B6D4",
    defaultConfig: {
      prompt: "Summarize this concisely in 3 action bullets:\n\n{{trigger.content}}",
      thinking_mode: false,
      strict_json: false,
      max_tools: 0,
      auto_hibernate_social: true,
      cloud_fallback: false,
    },
  },
  {
    type: "analyze_video",
    label: "AI Video & Vision Analyzer",
    lane: "local_gpu",
    category: "AI & MCP",
    description: "Extracts FFmpeg keyframes, dominant film color palette & audio hook energy, then runs Local Vision / 9B AI to generate viral hooks, scene beats & multi-platform captions.",
    color: "#EC4899",
    defaultConfig: {
      file_path: "{{trigger.file_path}}",
      asset_hash: "{{trigger.asset_hash}}",
      creative_goal: "Maximize 3-second hook retention and craft platform-native captions ready to publish.",
      platforms: ["tiktok", "instagram", "youtube", "x", "linkedin"],
      auto_hibernate_social: true,
      cloud_fallback: false,
    },
  },
  {
    type: "generate_social_pack",
    label: "Multi-Platform Caption Pack",
    lane: "local_gpu",
    category: "AI & MCP",
    description: "Transforms analyzed video data, scripts, or notes into tailored hooks, captions, hashtags & peak posting times across TikTok, IG, YouTube, X & LinkedIn.",
    color: "#F43F5E",
    defaultConfig: {
      source_text: "{{steps.step_1.ai_summary}}",
      brand_voice: "sharp, creator-native, retention-first",
      platforms: ["tiktok", "instagram", "youtube", "x", "linkedin"],
      auto_hibernate_social: true,
    },
  },
  {
    type: "extract_storyboard_beats",
    label: "Video Beats → Wired Storyboard",
    lane: "native_local",
    category: "Pulse Productivity",
    description: "Spawns extracted film color swatches & keyframe beat cards onto your Storyboard automatically wired with flow connectors.",
    color: "#8B5CF6",
    defaultConfig: {
      asset_hash: "{{steps.step_analyze.asset_hash}}",
      board_id: "",
    },
  },
  {
    type: "social_publish_pack",
    label: "Stage & Publish Social Pack",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Takes approved/edited captions from Human Review, saves to Caption Vault, dispatches optional Webhook/MCP auto-publishers, copies to clipboard & opens Social Spaces Split-View.",
    color: "#10B981",
    defaultConfig: {
      platform_posts: "{{steps.step_review.platform_posts}}",
      video_file_name: "{{steps.step_analyze.file_name}}",
      save_drafts: true,
      create_publish_tasks: true,
      copy_to_clipboard: true,
      open_social_space: true,
      webhook_url: "",
      mcp_server_id: "",
      mcp_tool_name: "",
    },
  },
  {
    type: "cloud_ai_prompt",
    label: "Cloud Frontier AI Prompt",
    lane: "external_cloud",
    category: "AI & MCP",
    description: "Runs on the async External/Cloud lane (Gemini, OpenAI, Anthropic) with retries & timeout without touching Local GPU VRAM.",
    color: "#A855F7",
    defaultConfig: {
      provider: "auto",
      model: "",
      prompt: "Analyze and refine this workflow data:\n\n{{trigger.content}}",
      enable_mcp_tools: false,
      timeout_secs: 30,
      max_retries: 2,
      backoff_ms: 500,
    },
  },
  {
    type: "mcp_tool",
    label: "Call Connected MCP Tool",
    lane: "external_cloud",
    category: "AI & MCP",
    description: "Invoke any tool exposed by an external stdio or remote HTTP MCP server with retry & backoff.",
    color: "#0EA5E9",
    defaultConfig: {
      server_id: "",
      tool_name: "",
      arguments: {},
      timeout_secs: 20,
      max_retries: 2,
      backoff_ms: 400,
    },
  },
  {
    type: "focus_shield",
    label: "Focus Shield Control",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Lock, unlock, or toggle native Social Spaces Focus Shield & audio mute.",
    color: "#F43F5E",
    defaultConfig: { action: "enable" },
  },
  {
    type: "social_action",
    label: "Social Spaces Action",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Hibernate social WebViews, toggle No-Feed blocker, or open a social account.",
    color: "#FB7185",
    defaultConfig: { action: "sleep_all", account_id: "" },
  },
  {
    type: "switch_workspace",
    label: "Switch Workspace View",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Navigate Pulse UI to any view or split-view layout automatically.",
    color: "#14B8A6",
    defaultConfig: { section: "today", split_view: "none" },
  },
  {
    type: "notify",
    label: "Desktop Notification",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Fire a native Windows desktop notification plus an in-app Pulse toast.",
    color: "#10B981",
    defaultConfig: {
      title: "Pulse Automation",
      body: "{{automation.name}} completed at {{now.time}}.",
    },
  },
  {
    type: "local_shell",
    label: "Local OS Shell / Script",
    lane: "native_local",
    category: "Workspace & OS",
    description: "Run a local PowerShell/OS command offline on the parallel Native Local lane (zero network).",
    color: "#22C55E",
    defaultConfig: {
      command: "Get-Date -Format 'yyyy-MM-dd HH:mm'",
      working_dir: "",
      timeout_secs: 15,
    },
  },
  {
    type: "http_request",
    label: "External HTTP Request",
    lane: "external_cloud",
    category: "Workspace & OS",
    description: "Call any REST/Webhook API on the async External lane with timeout, exponential backoff retries & offline detection.",
    color: "#3B82F6",
    defaultConfig: {
      method: "POST",
      url: "https://httpbin.org/post",
      headers: {},
      body: {},
      timeout_secs: 15,
      max_retries: 2,
      backoff_ms: 400,
    },
  },
  {
    type: "scrape_url",
    label: "Website Trend Scraper",
    lane: "external_cloud",
    category: "AI & MCP",
    description:
      "Scrape any webpage using Pulse's Rust Trend Engine — extracts headings, tables, trending keywords, metrics & diffs vs prior snapshot.",
    color: "#06B6D4",
    defaultConfig: {
      url: "https://news.ycombinator.com",
      selector: "",
      recipe_name: "Scheduled Trend Monitor",
    },
  },
  {
    type: "run_trend_pulse",
    label: "Autonomous Trend Sweep + AI",
    lane: "external_cloud",
    category: "AI & MCP",
    description:
      "Concurrently sweep all enabled Trend Collectors (Google Trends, HN, GitHub, Reddit, RSS), cluster breakouts, run Local/Cloud AI strategist synthesis, and feed DARWIN.",
    color: "#22D3EE",
    defaultConfig: {
      run_ai_synthesis: true,
      absorb_darwin: true,
      ai_engine: "auto",
    },
  },
  {
    type: "darwin_absorb",
    label: "Absorb Star → DARWIN Brain",
    lane: "native_local",
    category: "AI & MCP",
    description:
      "Absorb dynamic workflow output directly into DARWIN's evolving Constellation Brain with automatic semantic synapses and optional evolution.",
    color: "#34D399",
    defaultConfig: {
      title: "Automated Insight: {{trigger.title}}",
      content: "{{steps.step_1.output}}",
      kind: "thought",
      evolve: true,
    },
  },
  {
    type: "condition",
    label: "Condition Branch (If / Else)",
    lane: "native_local",
    category: "Flow & Safety",
    description: "Branch workflow execution along True or False paths based on dynamic values.",
    color: "#F59E0B",
    defaultConfig: {
      left: "{{trigger.content}}",
      operator: "contains",
      right: "https://",
    },
  },
  {
    type: "delay",
    label: "Delay / Wait",
    lane: "native_local",
    category: "Flow & Safety",
    description: "Non-blocking Tokio timer pause between workflow steps (skipped in dry-run).",
    color: "#94A3B8",
    defaultConfig: { seconds: 5 },
  },
  {
    type: "approval_gate",
    label: "Human Approval Gate",
    lane: "native_local",
    category: "Flow & Safety",
    description: "Pause workflow cleanly until you click Approve & Resume or Reject.",
    color: "#D97706",
    defaultConfig: {
      prompt: "Approve continuing {{automation.name}}?",
    },
  },
];

export function getTriggerMeta(type?: string): TriggerMeta {
  return TRIGGER_CATALOG.find((t) => t.type === type) ?? TRIGGER_CATALOG[0];
}

export function getNodeMeta(type?: string): NodeMeta {
  return NODE_CATALOG.find((n) => n.type === type) ?? NODE_CATALOG[0];
}

export function makeNewNode(nodeType: AutomationNodeType, existingNodes: AutomationNode[]): AutomationNode {
  const meta = getNodeMeta(nodeType);
  const idx = existingNodes.length + 1;
  let id = `step_${idx}`;
  while (existingNodes.some((n) => n.id === id)) {
    id = `step_${idx}_${Math.random().toString(36).slice(2, 5)}`;
  }
  const last = existingNodes[existingNodes.length - 1];
  return {
    id,
    node_type: nodeType,
    label: meta.label,
    x: last ? last.x + 330 : 80,
    y: last ? last.y : 110,
    config: JSON.parse(JSON.stringify(meta.defaultConfig)),
  };
}

export const AUTOMATION_TEMPLATES: {
  key: string;
  tag: string;
  input: UpsertAutomationInput;
}[] = [
  {
    key: "video-to-social-review-publish",
    tag: "Studio Video AI",
    input: {
      name: "Video Export Folder → AI Analysis → Taste Review → Social Post",
      description:
        "Watches your exports folder for new .mp4/.mov cuts, extracts keyframes + audio hook + palette via FFmpeg & Local GPU AI, pauses in the editable multi-platform Taste Review Studio, then stages & publishes your approved captions.",
      icon: "film",
      color: "#EC4899",
      enabled: false,
      strict_local: false,
      builder_mode: "linear",
      trigger: { type: "folder_watch", path: "~/Videos", extensions: "mp4,mov,webm", recursive: false },
      nodes: [
        {
          id: "step_analyze",
          node_type: "analyze_video",
          label: "AI Video & Keyframe Analysis",
          x: 80,
          y: 120,
          config: {
            file_path: "{{trigger.file_path}}",
            creative_goal: "Maximize 3-second hook retention and craft platform-native captions.",
            platforms: ["tiktok", "instagram", "youtube", "x", "linkedin"],
            auto_hibernate_social: true,
          },
        },
        {
          id: "step_review",
          node_type: "approval_gate",
          label: "Human Taste Review & Caption Editor",
          x: 420,
          y: 120,
          config: {
            prompt: "Edit hooks, captions, and hashtags per platform before staging & posting.",
            review_mode: "social_posts",
          },
        },
        {
          id: "step_publish",
          node_type: "social_publish_pack",
          label: "Stage & Publish Approved Pack",
          x: 760,
          y: 120,
          config: {
            platform_posts: "{{steps.step_review.platform_posts}}",
            video_file_name: "{{steps.step_analyze.file_name}}",
            save_drafts: true,
            create_publish_tasks: true,
            copy_to_clipboard: true,
            open_social_space: true,
            webhook_url: "",
          },
        },
      ],
      edges: [
        { id: "e-vs-1", from: "step_analyze", to: "step_review", condition_branch: null },
        { id: "e-vs-2", from: "step_review", to: "step_publish", condition_branch: null },
      ],
    },
  },
  {
    key: "video-to-wired-storyboard",
    tag: "Director AI",
    input: {
      name: "Video Drop → Auto-Wired Storyboard Beats & Film Palette",
      description:
        "Analyzes a reference or rough-cut video, extracts its 5-color grading palette and keyframe beats, and spawns an auto-wired flow diagram on your Storyboard.",
      icon: "clapperboard",
      color: "#8B5CF6",
      enabled: false,
      strict_local: true,
      builder_mode: "graph",
      trigger: { type: "manual", hotkey: "" },
      nodes: [
        {
          id: "step_analyze",
          node_type: "analyze_video",
          label: "Extract Keyframes, Palette & Beats",
          x: 80,
          y: 120,
          config: {
            file_path: "{{trigger.file_path}}",
            creative_goal: "Break down every visual beat, shot type, and camera transition.",
            platforms: ["tiktok", "youtube"],
            auto_hibernate_social: true,
          },
        },
        {
          id: "step_beats",
          node_type: "extract_storyboard_beats",
          label: "Spawn Wired Storyboard & Palette",
          x: 440,
          y: 120,
          config: {
            asset_hash: "{{steps.step_analyze.asset_hash}}",
            board_id: "",
          },
        },
      ],
      edges: [{ id: "e-vb-1", from: "step_analyze", to: "step_beats", condition_branch: null }],
    },
  },
  {
    key: "folder-asset-storyboard",
    tag: "Creator",
    input: {
      name: "Asset Drop → Storyboard & Edit Task",
      description: "Watches a local folder for .mp4/.png/.wav files, ingests them into the Rust Asset Vault, drops a Storyboard card, and adds an edit task.",
      icon: "folder",
      color: "#06B6D4",
      enabled: false,
      builder_mode: "graph",
      trigger: { type: "folder_watch", path: "~/Downloads", extensions: "mp4,png,jpg,wav", recursive: false },
      nodes: [
        {
          id: "step_1",
          node_type: "add_storyboard_card",
          label: "Ingest File → Storyboard",
          x: 80,
          y: 120,
          config: { board_id: "", card_type: "auto", title: "{{trigger.file_name}}", file_path: "{{trigger.file_path}}", duration_secs: 4 },
        },
        {
          id: "step_2",
          node_type: "create_task",
          label: "Create Edit Task",
          x: 420,
          y: 120,
          config: { title: "Edit dropped asset: {{trigger.file_name}}", horizon: "today", priority: 2, tags: ["video", "storyboard"], notes_md: "Path: {{trigger.file_path}}" },
        },
        {
          id: "step_3",
          node_type: "notify",
          label: "Notify Asset Ready",
          x: 760,
          y: 120,
          config: { title: "Asset Imported to Storyboard", body: "{{trigger.file_name}} is ready on your board." },
        },
      ],
      edges: [
        { id: "e1", from: "step_1", to: "step_2", condition_branch: null },
        { id: "e2", from: "step_2", to: "step_3", condition_branch: null },
      ],
    },
  },
  {
    key: "overdue-rescuer",
    tag: "Productivity",
    input: {
      name: "Overdue Task Rescuer + AI Plan",
      description: "When overdue tasks are detected, rolls them forward to Today cleanly and sends an executive summary.",
      icon: "calendar",
      color: "#F43F5E",
      enabled: true,
      builder_mode: "linear",
      trigger: { type: "pulse_event", event: "task_overdue", tag_filter: "" },
      nodes: [
        {
          id: "step_1",
          node_type: "pulse_tool",
          label: "Roll Overdue Tasks to Today",
          x: 80,
          y: 120,
          config: { tool_name: "pulse_reschedule_overdue", arguments: { target: "today" } },
        },
        {
          id: "step_2",
          node_type: "notify",
          label: "Notify Reschedule Complete",
          x: 420,
          y: 120,
          config: { title: "Overdue Tasks Rescued", body: "Moved overdue items into Today's command stack." },
        },
      ],
      edges: [{ id: "e1", from: "step_1", to: "step_2", condition_branch: null }],
    },
  },
  {
    key: "local-ai-caption-generator",
    tag: "Local GPU AI",
    input: {
      name: "Clipboard Idea → Local AI Viral Hooks",
      description: "Trigger via Ctrl+K or Hotkey to turn your latest copied idea into 3 platform hooks via Local GPU AI and save into Caption Vault.",
      icon: "brain",
      color: "#8B5CF6",
      enabled: true,
      builder_mode: "graph",
      trigger: { type: "manual", hotkey: "" },
      nodes: [
        {
          id: "step_1",
          node_type: "pulse_tool",
          label: "Read Recent Clipboard Vault",
          x: 80,
          y: 120,
          config: { tool_name: "pulse_list_clipboard", arguments: { limit: 3 } },
        },
        {
          id: "step_2",
          node_type: "local_ai_prompt",
          label: "Write 3 Short-Form Hooks (GPU)",
          x: 420,
          y: 120,
          config: {
            prompt: "Based on my latest clipboard items below, write 3 punchy 2-second TikTok/Reels hooks and a short caption:\n\n{{steps.step_1.output}}",
            enable_mcp_tools: false,
            fast_mode: true,
          },
        },
        {
          id: "step_3",
          node_type: "create_caption_draft",
          label: "Save AI Hooks to Caption Vault",
          x: 760,
          y: 120,
          config: {
            title: "AI Hooks ({{now.date}} {{now.time}})",
            platform: "tiktok",
            hook: "Generated by Local GPU AI",
            caption: "{{steps.step_2.output.content}}",
            hashtags: ["#ai", "#hooks", "#reels"],
          },
        },
      ],
      edges: [
        { id: "e1", from: "step_1", to: "step_2", condition_branch: null },
        { id: "e2", from: "step_2", to: "step_3", condition_branch: null },
      ],
    },
  },
  {
    key: "branching-url-triage",
    tag: "Branching",
    input: {
      name: "Smart Link Triage (If / Else Graph)",
      description: "Demonstrates real Graph branching: checks if copied link is YouTube/TikTok → Caption Vault, else → Scratchpad Research Note.",
      icon: "git-branch",
      color: "#F59E0B",
      enabled: false,
      builder_mode: "graph",
      trigger: { type: "manual", hotkey: "" },
      nodes: [
        {
          id: "step_1",
          node_type: "condition",
          label: "Is Video Platform Link?",
          x: 80,
          y: 160,
          config: { left: "{{trigger.content}}", operator: "regex", right: "(tiktok\\.com|youtube\\.com|youtu\\.be|instagram\\.com)" },
        },
        {
          id: "step_2",
          node_type: "create_caption_draft",
          label: "Save Video Ref Draft",
          x: 450,
          y: 50,
          config: { title: "Video Ref ({{now.date}})", platform: "tiktok", hook: "Video study", caption: "{{trigger.content}}", hashtags: ["#video"] },
        },
        {
          id: "step_3",
          node_type: "create_note",
          label: "Save Reading Note",
          x: 450,
          y: 260,
          config: { title: "Web Reference ({{now.date}})", content_md: "Saved link: {{trigger.content}}", pinned: false },
        },
      ],
      edges: [
        { id: "e-true", from: "step_1", to: "step_2", condition_branch: "true" },
        { id: "e-false", from: "step_1", to: "step_3", condition_branch: "false" },
      ],
    },
  },
];
