// Shapes returned by the Rust backend (see src-tauri/src/lib.rs).

export interface HardwareInfo {
  cpu: {
    name: string;
    physicalCores: number;
    logicalThreads: number;
  };
  memory: {
    totalBytes: number;
    availableBytes: number;
    usedBytes: number;
    bandwidthGbps: number;
    bandwidthEstimated: boolean;
  };
  gpus: GpuInfo[];
}

export interface GpuInfo {
  name: string;
  vendorId: number;
  deviceId: number;
  dedicatedVramBytes: number;
  sharedMemoryBytes: number;
  gpuType: string;
  isSoftware: boolean;
  freeVramBytes: number | null;
  usedVramBytes: number | null;
  bandwidthGbps: number | null;
}

export interface Recommendation {
  model: {
    repo_id: string;
    model_name: string;
    quantization: string;
    download_url: string;
    file_size_bytes: number;
    context_length: number | null;
    expert_count: number | null;
    expert_used_count: number | null;
  };
  estimate: {
    memory_bytes: number;
    tokens_per_second: number;
    class: "RunWell" | "Tight" | "WontRun";
    device: "Gpu" | "Cpu" | null;
  };
}
