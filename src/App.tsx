import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import ModelCard from "./components/ModelCard";
import type { HardwareInfo, Recommendation } from "./types";
import "./App.css";

const CONTEXT_OPTIONS = [2048, 4096, 8192, 16384, 32768];

function formatGB(bytes: number): string {
  return `${(bytes / 1024 ** 3).toFixed(2)} GB`;
}

function getVendorName(vendorId: number): string {
  switch (vendorId) {
    case 0x8086: return "Intel";
    case 0x10de: return "NVIDIA";
    case 0x1002: return "AMD";
    default: return `Vendor ${vendorId.toString(16)}`;
  }
}

function getGpuType(type: string): string {
  switch (type) {
    case "integrated": return "Integrated GPU";
    case "dedicated": return "Dedicated GPU";
    case "software": return "Software adapter";
    default: return "Unknown type";
  }
}

function formatGpuMemory(bytes: number): string {
  return bytes > 0 ? formatGB(bytes) : "Not reported";
}

function App() {
  const [hardware, setHardware] = useState<HardwareInfo | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [context, setContext] = useState(4096);
  const [recommendations, setRecommendations] = useState<Recommendation[] | null>(null);
  const [recLoading, setRecLoading] = useState(false);
  const [recError, setRecError] = useState("");
  const [catalogInfo, setCatalogInfo] = useState("");

  const scanHardware = useCallback(async () => {
    setLoading(true);
    setError("");

    try {
      setHardware(await invoke<HardwareInfo>("scan_hardware"));
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    invoke<string>("get_catalog_info")
      .then(setCatalogInfo)
      .catch((err) => console.error("Catalog loading failed:", err));
  }, []);

  useEffect(() => {
    void scanHardware();
  }, [scanHardware]);

  // Re-run the estimate when the hardware or the context size changes.
  // `cancelled` drops the answer of an outdated request.
  useEffect(() => {
    if (!hardware) return;

    let cancelled = false;
    setRecLoading(true);
    setRecError("");

    invoke<Recommendation[]>("get_model_recommendations", {
      hardwareInfo: hardware,
      selectedContext: context,
    })
      .then((result) => {
        if (!cancelled) setRecommendations(result);
      })
      .catch((err) => {
        if (!cancelled) setRecError(String(err));
      })
      .finally(() => {
        if (!cancelled) setRecLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [hardware, context]);

  const memoryUsage =
    hardware && hardware.memory.totalBytes > 0
      ? (hardware.memory.usedBytes / hardware.memory.totalBytes) * 100
      : 0;

  return (
    <main className="app">
      <header className="header">
        <div>
          <p className="eyebrow">LOCAL LLM FIT CHECKER</p>
          <h1>Your PC</h1>
          <p className="subtitle">
            Hardware specifications detected on this machine.
          </p>
        </div>

        <button
          className="refresh-button"
          onClick={() => void scanHardware()}
          disabled={loading}
        >
          {loading ? "Scanning..." : "↻ Refresh"}
        </button>
      </header>

      {loading && !hardware && (
        <p className="status">Scanning your hardware...</p>
      )}

      {error && (
        <div className="error">
          <strong>Hardware scan failed</strong>
          <p>{error}</p>
          <button onClick={() => void scanHardware()}>Try again</button>
        </div>
      )}

      {hardware && (
        <section className="hardware-grid">
          <article className="hardware-card">
            <div className="card-heading">
              <span className="card-icon">CPU</span>
              <span className="card-label">PROCESSOR</span>
            </div>

            <h2>{hardware.cpu.name}</h2>

            <div className="spec-row">
              <span>Physical cores</span>
              <strong>{hardware.cpu.physicalCores}</strong>
            </div>

            <div className="spec-row">
              <span>Logical threads</span>
              <strong>{hardware.cpu.logicalThreads}</strong>
            </div>
          </article>

          <article className="hardware-card">
            <div className="card-heading">
              <span className="card-icon">RAM</span>
              <span className="card-label">SYSTEM MEMORY</span>
            </div>

            <h2>{formatGB(hardware.memory.totalBytes)}</h2>
            <p className="subtitle">Total installed memory</p>

            <div className="memory-bar">
              <div style={{ width: `${memoryUsage}%` }} />
            </div>

            <div className="spec-row">
              <span>Used memory</span>
              <strong>{formatGB(hardware.memory.usedBytes)}</strong>
            </div>

            <div className="spec-row">
              <span>Available memory</span>
              <strong>{formatGB(hardware.memory.availableBytes)}</strong>
            </div>

            <div className="spec-row">
              <span>Bandwidth</span>
              <strong>
                {hardware.memory.bandwidthEstimated ? "~" : ""}
                {hardware.memory.bandwidthGbps.toFixed(0)} GB/s
              </strong>
            </div>
          </article>
        </section>
      )}

      {hardware && (
        <section className="gpu-section">
          <div className="section-heading">
            <h2>Graphics processors</h2>
            <span>
              {hardware.gpus.length} {hardware.gpus.length === 1 ? "adapter" : "adapters"} detected
            </span>
          </div>

          <div className="hardware-grid">
            {hardware.gpus.map((gpu, index) => (
              <article
                className="hardware-card"
                key={`${gpu.vendorId}-${gpu.deviceId}-${index}`}
              >
                <div className="card-heading">
                  <span className="card-icon">GPU</span>
                  <span className="card-label">{getGpuType(gpu.gpuType)}</span>
                </div>

                <h2>{gpu.name}</h2>

                <div className="spec-row">
                  <span>Manufacturer</span>
                  <strong>{getVendorName(gpu.vendorId)}</strong>
                </div>

                <div className="spec-row">
                  <span>Vendor ID</span>
                  <strong>0x{gpu.vendorId.toString(16).toUpperCase()}</strong>
                </div>

                <div className="spec-row">
                  <span>Device ID</span>
                  <strong>0x{gpu.deviceId.toString(16).toUpperCase()}</strong>
                </div>

                <div className="spec-row">
                  <span>Dedicated VRAM</span>
                  <strong>{formatGpuMemory(gpu.dedicatedVramBytes)}</strong>
                </div>

                <div className="spec-row">
                  <span>Free VRAM</span>
                  <strong>
                    {gpu.freeVramBytes != null
                      ? formatGB(gpu.freeVramBytes)
                      : "Not available"}
                  </strong>
                </div>

                <div className="spec-row">
                  <span>Used VRAM</span>
                  <strong>
                    {gpu.usedVramBytes != null
                      ? formatGB(gpu.usedVramBytes)
                      : "Not available"}
                  </strong>
                </div>

                <div className="spec-row">
                  <span>Memory bandwidth</span>
                  <strong>
                    {gpu.bandwidthGbps != null
                      ? `${gpu.bandwidthGbps.toFixed(0)} GB/s`
                      : "Not available"}
                  </strong>
                </div>
              </article>
            ))}
          </div>
        </section>
      )}

      {recError && (
        <div className="error">
          <strong>Recommendations failed</strong>
          <p>{recError}</p>
        </div>
      )}

      {hardware && (
        <section className="gpu-section">
          <div className="section-heading">
            <h2>Model recommendations</h2>

            <label className="context-picker">
              Context
              <select
                value={context}
                onChange={(event) => setContext(Number(event.target.value))}
              >
                {CONTEXT_OPTIONS.map((value) => (
                  <option key={value} value={value}>
                    {value.toLocaleString()} tokens
                  </option>
                ))}
              </select>
            </label>
          </div>

          {recLoading && !recommendations && <p className="status">Estimating...</p>}

          {recommendations && recommendations.length === 0 && !recLoading && (
            <p className="status">
              No model in the catalog runs well on this machine at this context
              size. Try a smaller context.
            </p>
          )}

          {recommendations && recommendations.length > 0 && (
            <div className="hardware-grid">
              {recommendations.map((item) => (
                <ModelCard
                  key={`${item.model.repo_id}-${item.model.quantization}-${item.model.model_name}`}
                  {...item}
                />
              ))}
            </div>
          )}
        </section>
      )}

      <footer>
        Hardware detection · Windows · Rust backend
        {catalogInfo && ` · ${catalogInfo}`}
      </footer>
    </main>
  );
}

export default App;