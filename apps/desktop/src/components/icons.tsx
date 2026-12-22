// App icons: Phosphor (regular weight, duotone in app glyphs), exported under the names the views use.
import type { ComponentType, CSSProperties, MouseEventHandler } from "react";
import {
  PulseIcon, ArrowRightIcon, ArrowUpIcon, ArrowCircleUpIcon, ArrowUpRightIcon, BellSimpleIcon, BellRingingIcon, RobotIcon, CubeIcon, BrainIcon,
  CheckIcon, ChecksIcon, CaretDownIcon, CaretDoubleLeftIcon, CaretDoubleRightIcon, WarningCircleIcon, CheckCircleIcon, ColumnsIcon, CopyIcon, CpuIcon,
  DownloadSimpleIcon, ArrowSquareOutIcon, FileCodeIcon, FolderOpenIcon, DiamondIcon, GitBranchIcon, GlobeSimpleIcon, DotsNineIcon, HouseSimpleIcon, InfoIcon,
  TranslateIcon, SquaresFourIcon, LinkSimpleIcon, TreeStructureIcon, CircleNotchIcon, ArrowsOutSimpleIcon, ChatCircleIcon, NotePencilIcon, ArrowsInSimpleIcon,
  MonitorIcon, MoonIcon, DotsThreeIcon, CursorIcon, NotebookIcon, PlayIcon, PlugIcon, PlusIcon, ArrowsClockwiseIcon, ArrowClockwiseIcon, ArrowCounterClockwiseIcon, RowsIcon,
  MagnifyingGlassIcon, HardDrivesIcon, GearSixIcon, SparkleIcon, StopIcon, TerminalWindowIcon, SunIcon, TrashIcon, LinkBreakIcon, WrenchIcon, XIcon,
  SlidersHorizontalIcon, EyeIcon, EyeSlashIcon, PaperclipIcon, FolderSimpleIcon, FolderSimplePlusIcon, LightningIcon, AtIcon, PencilSimpleIcon,
  CaretRightIcon, ImageIcon, FilePdfIcon, FileIcon, FileTextIcon, CodeIcon, BrowserIcon, LockSimpleIcon, FoldersIcon, ChatsCircleIcon, BookOpenIcon,
  ArrowLeftIcon, SidebarSimpleIcon, FloppyDiskIcon, LightbulbIcon, MagicWandIcon, ClockIcon, MicrophoneIcon, WaveformIcon, ShapesIcon, TableIcon, FlowArrowIcon, PrinterIcon, WarningIcon, ShareNetworkIcon, type IconProps as PIconProps, type IconWeight,
} from "@phosphor-icons/react";

export type IconProps = {
  size?: number | string;
  className?: string;
  style?: CSSProperties;
  strokeWidth?: number;
  weight?: IconWeight;
  onClick?: MouseEventHandler<SVGSVGElement>;
  "aria-hidden"?: boolean;
};
export type Icon = ComponentType<IconProps>;

const mk = (I: ComponentType<PIconProps>, def: IconWeight = "regular"): Icon => {
  const C = ({ strokeWidth: _s, weight, size = 24, ...rest }: IconProps) => <I weight={weight ?? def} size={size} {...rest} />;
  return C;
};

export const Activity = mk(PulseIcon);
export const ArrowRight = mk(ArrowRightIcon);
export const ArrowUp = mk(ArrowUpIcon, "bold");
export const ArrowUpCircle = mk(ArrowCircleUpIcon);
export const ArrowUpRight = mk(ArrowUpRightIcon);
export const Bell = mk(BellSimpleIcon);
export const BellRing = mk(BellRingingIcon);
export const Bot = mk(RobotIcon);
export const Box = mk(CubeIcon);
export const Brain = mk(BrainIcon);
export const Check = mk(CheckIcon, "bold");
export const CheckCheck = mk(ChecksIcon);
export const ChevronDown = mk(CaretDownIcon);
export const ChevronsLeft = mk(CaretDoubleLeftIcon);
export const ChevronsRight = mk(CaretDoubleRightIcon);
export const CircleAlert = mk(WarningCircleIcon);
export const CircleCheck = mk(CheckCircleIcon);
export const Columns3 = mk(ColumnsIcon);
export const Copy = mk(CopyIcon);
export const Cpu = mk(CpuIcon);
export const Download = mk(DownloadSimpleIcon);
export const ExternalLink = mk(ArrowSquareOutIcon);
export const FileCode2 = mk(FileCodeIcon);
export const FolderOpen = mk(FolderOpenIcon);
export const Gem = mk(DiamondIcon);
export const GitBranch = mk(GitBranchIcon);
export const Globe = mk(GlobeSimpleIcon);
export const Grid3x3 = mk(DotsNineIcon, "bold");
export const House = mk(HouseSimpleIcon);
export const Info = mk(InfoIcon);
export const Languages = mk(TranslateIcon);
export const LayoutGrid = mk(SquaresFourIcon);
export const Link2 = mk(LinkSimpleIcon);
export const ListTree = mk(TreeStructureIcon);
export const Loader2 = mk(CircleNotchIcon, "bold");
export const Maximize2 = mk(ArrowsOutSimpleIcon);
export const MessageSquare = mk(ChatCircleIcon);
export const MessageSquarePlus = mk(NotePencilIcon);
export const Minimize2 = mk(ArrowsInSimpleIcon);
export const Monitor = mk(MonitorIcon);
export const Moon = mk(MoonIcon);
export const MoreHorizontal = mk(DotsThreeIcon, "bold");
export const MousePointer2 = mk(CursorIcon);
export const NotebookPen = mk(NotebookIcon);
export const Notebook = mk(NotebookIcon);
export const Play = mk(PlayIcon, "fill");
export const Plug = mk(PlugIcon);
export const Plus = mk(PlusIcon);
export const RefreshCw = mk(ArrowsClockwiseIcon);
export const RotateCw = mk(ArrowClockwiseIcon);
export const RotateCcw = mk(ArrowCounterClockwiseIcon);
export const Rows3 = mk(RowsIcon);
export const Search = mk(MagnifyingGlassIcon);
export const Server = mk(HardDrivesIcon);
export const Settings = mk(GearSixIcon);
export const Sliders = mk(SlidersHorizontalIcon);
export const Sparkles = mk(SparkleIcon);
export const Square = mk(StopIcon, "fill");
export const SquareTerminal = mk(TerminalWindowIcon);
export const Sun = mk(SunIcon);
export const Trash2 = mk(TrashIcon);
export const Unlink = mk(LinkBreakIcon);
export const Wrench = mk(WrenchIcon);
export const X = mk(XIcon);
export const Eye = mk(EyeIcon);
export const EyeOff = mk(EyeSlashIcon);
export const Paperclip = mk(PaperclipIcon);
export const Folder = mk(FolderSimpleIcon);
export const FolderPlus = mk(FolderSimplePlusIcon);
export const Zap = mk(LightningIcon);
export const AtSign = mk(AtIcon);
export const Pencil = mk(PencilSimpleIcon);
export const ChevronRight = mk(CaretRightIcon);
export const ImageIc = mk(ImageIcon);
export const FilePdf = mk(FilePdfIcon);
export const FileIc = mk(FileIcon);
export const FileText = mk(FileTextIcon);
export const Code = mk(CodeIcon);
export const Browser = mk(BrowserIcon);
export const Lock = mk(LockSimpleIcon);
export const Folders = mk(FoldersIcon);
export const Chats = mk(ChatsCircleIcon);
export const BookOpen = mk(BookOpenIcon);
export const ArrowLeft = mk(ArrowLeftIcon);
export const PanelRight = mk(SidebarSimpleIcon);
export const Save = mk(FloppyDiskIcon);
export const Lightbulb = mk(LightbulbIcon);
export const Wand = mk(MagicWandIcon);
export const Clock = mk(ClockIcon);
export const Mic = mk(MicrophoneIcon);
export const Waveform = mk(WaveformIcon);
export const Shapes = mk(ShapesIcon);
export const Table = mk(TableIcon);
export const Flow = mk(FlowArrowIcon);
export const Printer = mk(PrinterIcon);
export const Warning = mk(WarningIcon);
export const Share = mk(ShareNetworkIcon);
