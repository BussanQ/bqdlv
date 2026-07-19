import { create } from "zustand";
import type { TaskState } from "../api/types";

export type Filter = "all" | TaskState;

interface UiState {
  filter: Filter;
  selectedTaskId: string | null;
  addDialogOpen: boolean;
  settingsOpen: boolean;
  setFilter: (filter: Filter) => void;
  selectTask: (id: string | null) => void;
  setAddDialogOpen: (open: boolean) => void;
  setSettingsOpen: (open: boolean) => void;
}

export const useUiStore = create<UiState>((set) => ({
  filter: "all",
  selectedTaskId: null,
  addDialogOpen: false,
  settingsOpen: false,
  setFilter: (filter) => set({ filter }),
  selectTask: (selectedTaskId) => set({ selectedTaskId }),
  setAddDialogOpen: (addDialogOpen) => set({ addDialogOpen }),
  setSettingsOpen: (settingsOpen) => set({ settingsOpen }),
}));
