import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, describe, expect, it } from "vitest";
import { App } from "../App";

describe("Raven 1.2.0 UI (1-Click Engine Installer, Supported Sites Tab, Text-Free Line Boil & i18n)", () => {
  beforeEach(() => {
    localStorage.clear();
  });

  it("renders intro animation automatically and allows skipping to the main workspace", async () => {
    const user = userEvent.setup();
    render(<App />);

    const skipButton = screen.getByRole("button", { name: /pular abertura/i });
    expect(skipButton).toBeInTheDocument();

    await user.click(skipButton);
    expect(screen.getByRole("heading", { level: 1, name: "Raven" })).toBeInTheDocument();
  });

  it("manages 4-level Line Boil, theme, language (pt-BR -> en-US), and Ed25519 status in Settings", async () => {
    const user = userEvent.setup();
    const { container } = render(<App />);

    await user.click(screen.getByRole("button", { name: /pular abertura/i }));
    await user.click(screen.getByRole("button", { name: /configurações/i }));

    const shell = container.querySelector(".app-shell");
    expect(shell).toHaveAttribute("data-boil-intensity", "balanced");
    expect(shell).toHaveAttribute("data-boil-active", "true");
    expect(container.querySelector("#raven-boil-art-1")).toBeInTheDocument();
    expect(container.querySelector("#raven-boil-frame-1")).toBeInTheDocument();
    expect(container.querySelector("#raven-boil-text-1")).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /^sutil$/i }));
    expect(shell).toHaveAttribute("data-boil-intensity", "subtle");

    expect(screen.getByText(/assinatura ed25519 verificada/i)).toBeInTheDocument();

    // Switch UI language to English live
    await user.click(screen.getByRole("button", { name: /^english$/i }));
    expect(screen.getByRole("heading", { name: /^settings$/i })).toBeInTheDocument();
  });

  it("displays an exclusive mascot reaction ONLY for Raven Content Policy blocks (synthetic test)", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: /pular abertura/i }));

    await user.click(screen.getByText(/experimentar com links de teste/i));
    await user.click(screen.getByRole("button", { name: /bloqueio de política/i }));
    await user.click(screen.getByRole("button", { name: /^analisar$/i }));

    expect(
      await screen.findByText(/download bloqueado pela política de conteúdo do raven\./i)
    ).toBeInTheDocument();

    expect(
      screen.getByRole("heading", {
        level: 2,
        name: /credo isso está podre!|você é maluco de me alimentar com isso!\? cretino!|prefiro morrer de fome/i,
      })
    ).toBeInTheDocument();
  });

  it("analyzes a playlist, keeps policy-blocked items disabled, and enqueues selected items", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: /pular abertura/i }));
    await user.click(screen.getByText(/experimentar com links de teste/i));
    await user.click(screen.getByRole("button", { name: /playlist \(amostra\)/i }));
    await user.click(screen.getByRole("button", { name: /analisar playlist/i }));

    expect(await screen.findByText(/playlist detectada/i)).toBeInTheDocument();
    expect(screen.getByText(/^bloqueado pela política$/i)).toBeInTheDocument();

    const checkboxes = screen.getAllByRole("checkbox");
    expect(checkboxes[2]).toBeDisabled();

    await user.click(screen.getByRole("button", { name: /adicionar 2 selecionados à fila/i }));
    expect(await screen.findByText(/fila de downloads \(2\)/i)).toBeInTheDocument();
  });

  it("validates trim bounds and runs GIF export into searchable Nest with Open Folder action", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: /pular abertura/i }));
    await user.click(screen.getByText(/experimentar com links de teste/i));
    await user.click(screen.getByRole("button", { name: /amostra mp4/i }));
    await user.click(screen.getByRole("button", { name: /^analisar$/i }));

    await user.click(await screen.findByRole("button", { name: /gif/i }));

    const startInput = screen.getByLabelText(/início \(s\)/i);
    const endInput = screen.getByLabelText(/fim \(s\)/i);
    await user.type(startInput, "4");
    await user.type(endInput, "2");
    expect(screen.getByText(/tempo final do corte precisa ser maior/i)).toBeInTheDocument();

    await user.clear(startInput);
    await user.clear(endInput);
    await user.type(startInput, "1");
    await user.type(endInput, "3");

    await user.click(screen.getByRole("button", { name: /adicionar à fila \(gif\)/i }));
    await waitFor(() => {
      expect(
        screen.getAllByText(/flower \(amostra mp4 de prévia\)\.gif/i).length
      ).toBeGreaterThanOrEqual(1);
    });
    expect(screen.getAllByRole("button", { name: /abrir pasta/i }).length).toBeGreaterThanOrEqual(1);
  });

  it("opens the Supported Sites & Formats tab, filters platforms, and runs 1-click missing engine installer", async () => {
    const user = userEvent.setup();
    render(<App />);

    await user.click(screen.getByRole("button", { name: /pular abertura/i }));
    expect(screen.getByText("v1.2.0")).toBeInTheDocument();

    const supportedTab = screen.getByRole("tab", { name: /sites e formatos/i });
    await user.click(supportedTab);
    expect(supportedTab).toHaveAttribute("aria-selected", "true");

    expect(screen.getByRole("heading", { name: /sites e formatos suportados/i })).toBeInTheDocument();
    expect(screen.getByText("YouTube")).toBeInTheDocument();
    expect(screen.getByText("Pinterest")).toBeInTheDocument();
    expect(screen.getByText(".mp4")).toBeInTheDocument();

    const installBtn = screen.getByRole("button", { name: /instalar motores faltantes/i });
    await user.click(installBtn);

    await waitFor(() => {
      expect(screen.getByText(/yt-dlp: ativo/i)).toBeInTheDocument();
      expect(screen.getByText(/ffmpeg: ativo/i)).toBeInTheDocument();
      expect(screen.getByText(/deno: ativo/i)).toBeInTheDocument();
    });

    const search = screen.getByRole("searchbox", { name: /buscar site, domínio ou formato/i });
    await user.type(search, "twitch");
    expect(screen.getByText(/streaming e vídeo/i)).toBeInTheDocument();
    expect(screen.queryByText("Pinterest")).not.toBeInTheDocument();

    await user.clear(search);
    await user.type(search, "gif");
    expect(screen.getByText(/clipe animado/i)).toBeInTheDocument();
  });
});
