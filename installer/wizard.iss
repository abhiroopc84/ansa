// Keep native setup pages underneath the custom UI: Inno still owns the
// selected directory, tasks, restart handling and post-install run list.
//
// The drawing here shares one language with the app's own setup card: a flat
// canvas, a prompt-marked title, rows of label plus one muted line, keycaps in
// Geist Mono, and a footer that carries progress and keyboard hints. Greys
// only — emphasis is a lighter tone, never a hue.
const
  Paper = $0F0F0F;
  Ink = $EEEEEE;
  Muted = $A8A8A8;
  Quiet = $7C7C7C;
  Line = $262626;
  KeyFill = $232323;
  KeyLine = $383838;
  Home = 0;
  Options = 1;
  License = 2;
  Installing = 3;
  Done = 4;

  Primary = 0;
  Customize = 1;
  ReadLicense = 2;
  GoBack = 3;
  ChangeDir = 4;
  Startup = 5;
  Desktop = 6;
  Minimize = 7;
  Dismiss = 8;
  UI = 'Geist';
  Bold = 'Geist SemiBold';
  Mono = 'Geist Mono';
  Mark = 'Micro 5';
  FR_PRIVATE = $10;

var
  Surface: TPanel;
  Progress: TBitmapImage;
  Page: Integer;
  Art: TCanvas;
  Reader: TMemo;
  Buttons: array[0..8] of TPanel;
  Faces: array[0..8] of TBitmapImage;
  Previous, Percent: Integer;
  Advance: TNotifyEvent;
  FontFiles: array[0..3] of String;

function BitBlt(Dest, X, Y, W, H, Source, SX, SY, Mode: Integer): Boolean;
  external 'BitBlt@gdi32.dll stdcall';

procedure Activate(Sender: TObject); forward;

function AddFontResourceEx(Path: String; Flags, Reserved: Integer): Integer;
  external 'AddFontResourceExW@gdi32.dll stdcall';
function RemoveFontResourceEx(Path: String; Flags, Reserved: Integer): Boolean;
  external 'RemoveFontResourceExW@gdi32.dll stdcall';
function CreateRoundRectRgn(L, T, R, B, W, H: Integer): Integer;
  external 'CreateRoundRectRgn@gdi32.dll stdcall';
function SetWindowRgn(Wnd, Region: Integer; Redraw: Boolean): Integer;
  external 'SetWindowRgn@user32.dll stdcall';
function DeleteObject(Obj: Integer): Boolean;
  external 'DeleteObject@gdi32.dll stdcall';
function GetDpiForWindow(Wnd: Integer): Integer;
  external 'GetDpiForWindow@user32.dll stdcall delayload';

procedure LoadFace(Index: Integer; FileName: String);
var
  Path: String;
begin
  ExtractTemporaryFile(FileName);
  Path := ExpandConstant('{tmp}\') + FileName;
  if AddFontResourceEx(Path, FR_PRIVATE, 0) > 0 then FontFiles[Index] := Path
  else Log('Could not load wizard font: ' + FileName);
end;

procedure DeinitializeSetup;
var
  I: Integer;
begin
  for I := 0 to 3 do
    if FontFiles[I] <> '' then RemoveFontResourceEx(FontFiles[I], FR_PRIVATE, 0);
end;

procedure RoundWizard;
var
  Diameter, Region: Integer;
begin
  // Inno scales dialog units by font metrics, not just monitor DPI.
  try
    Diameter := 2 * MulDiv(16, GetDpiForWindow(WizardForm.Handle), 96);
  except
    Diameter := ScaleX(32); // Windows 10 before version 1607
  end;
  Region := CreateRoundRectRgn(0, 0, WizardForm.Width+1, WizardForm.Height+1,
    Diameter, Diameter);
  // Windows owns the region only after a successful call.
  if Region <> 0 then
    if SetWindowRgn(WizardForm.Handle, Region, True) = 0 then DeleteObject(Region);
end;

procedure Box(X, Y, W, H, Radius, Color: Integer);
begin
  Art.Brush.Color := Color;
  Art.Pen.Color := Color;
  Art.RoundRect(ScaleX(X), ScaleY(Y), ScaleX(X+W), ScaleY(Y+H),
    ScaleX(2*Radius), ScaleY(2*Radius));
end;

// A negative width aligns the text to the right edge of its column.
procedure CaptionAt(X, Y, Width, Size, Color: Integer; Face, S: String);
var
  Left: Integer;
begin
  Art.Font.Name := Face;
  Art.Font.Height := -ScaleY(Size);
  Art.Font.Color := Color;
  Art.Brush.Style := bsClear;
  Left := ScaleX(X);
  if Width < 0 then Left := Left - Art.TextWidth(S)
  else if Width > 0 then Left := Left + (ScaleX(Width) - Art.TextWidth(S)) div 2;
  Art.TextOut(Left, ScaleY(Y) - Art.TextHeight('Ag') div 2, S);
  Art.Brush.Style := bsSolid;
end;

// The page title: one line at the content column, sized like the app's card
// headings.
procedure PageTitle(X, Y: Integer; Title: String);
begin
  CaptionAt(X, Y, 0, 21, Ink, Bold, Title);
end;

procedure Keycap(X, Y, W, H: Integer; Name: String);
begin
  Box(X, Y, W, H, 7, KeyLine);
  Box(X+1, Y+1, W-2, H-2, 6, KeyFill);
  CaptionAt(X, Y + H div 2, W, 11, Muted, Mono, Name);
end;

// Each action is a tab stop with its own caption and a slice of the artwork.
procedure PaintButton(Sender: TObject);
var
  B: TPanel;
  C: TCanvas;
begin
  B := TPanel(Sender);
  C := Faces[B.Tag].Bitmap.Canvas;
  BitBlt(C.Handle, 0, 0, B.Width, B.Height, Art.Handle, B.Left, B.Top, $CC0020);
  if B.Focused then begin
    if B.Tag = Primary then C.Pen.Color := Paper
    else C.Pen.Color := Quiet;
    C.Brush.Style := bsClear;
    C.RoundRect(0, 0, B.Width, B.Height, ScaleX(10), ScaleY(10));
    C.Brush.Style := bsSolid;
  end;
  Faces[B.Tag].Refresh;
end;

procedure Action(Id, X, Y, W, H: Integer; Name: String);
var
  B: TPanel;
  F: TBitmapImage;
begin
  B := Buttons[Id];
  F := Faces[Id];
  B.Caption := Name;
  B.SetBounds(ScaleX(X), ScaleY(Y), ScaleX(W), ScaleY(H));
  F.Bitmap.Width := B.Width;
  F.Bitmap.Height := B.Height;
  PaintButton(B);
  B.Show;
end;

procedure Row(Y: Integer);
begin
  Box(48, Y, 624, 1, 0, Line);
end;

procedure RowLabel(Y: Integer; Name, Detail: String);
begin
  CaptionAt(48, Y+18, 0, 14, Ink, UI, Name);
  if Detail <> '' then CaptionAt(48, Y+37, 0, 11, Quiet, UI, Detail);
end;

procedure Toggle(Y, Id: Integer; Name, Detail, Task: String);
begin
  RowLabel(Y, Name, Detail);
  if WizardIsTaskSelected(Task) then begin
    Box(636, Y+8, 36, 20, 10, Ink);
    Box(652, Y+10, 16, 16, 8, Paper);
  end else begin
    Box(636, Y+8, 36, 20, 10, KeyLine);
    Box(640, Y+10, 16, 16, 8, Muted);
  end;
  Action(Id, 46, Y, 630, 50, Name);
end;

procedure InstallAction(Y, H: Integer; Name: String);
var
  Mid: Integer;
begin
  Mid := Y + H div 2;
  Box(48, Y, 624, H, 12, Ink);
  CaptionAt(68, Mid, 0, 16, Paper, Bold, Name);
  Box(588, Mid-13, 72, 26, 6, $D0D0D0);
  CaptionAt(588, Mid, 54, 12, Paper, Mono, 'Enter');
  CaptionAt(637, Mid, 16, 13, Paper, UI, #8629);
  Action(Primary, 45, Y-3, 630, H+6, Name);
end;

procedure DrawHome;
begin
  CaptionAt(48, 126, 0, 42, Ink, Bold, 'Install ansa.');
  CaptionAt(48, 170, 0, 42, Muted, Bold, 'Then press Ctrl + Space.');
  CaptionAt(48, 210, 0, 13, Quiet, UI,
    'The default shortcut. You can change it any time in Ansa.');
  InstallAction(238, 56, 'Install for Windows');
  CaptionAt(48, 318, 0, 13, Muted, UI, 'Just for you  '+#183+'  No admin required');
  // Sliders glyph, drawn from bars rather than letterforms so it stays crisp.
  Box(556, 314, 12, 1, 0, Muted);
  Box(556, 321, 12, 1, 0, Muted);
  Box(557, 312, 4, 4, 2, Muted);
  Box(563, 319, 4, 4, 2, Muted);
  CaptionAt(574, 318, 0, 13, Muted, UI, 'Customize');
  Action(Customize, 546, 302, 126, 34, 'Customize');
  CaptionAt(48, 452, 0, 12, Quiet, UI,
    'Installing means you accept the Apache 2.0 license.');
  CaptionAt(360, 452, 0, 12, Muted, UI, 'Read license');
  Box(360, 459, 74, 1, 0, Muted);
  Action(ReadLicense, 352, 438, 124, 30, 'Read license');
  CaptionAt(672, 452, -1, 12, Quiet, Mono, 'v{#AppVersion}');
end;

procedure DrawOptions;
var
  I: Integer;
  Dir: String;
begin
  PageTitle(56, 74, 'Customize');
  for I := 0 to 4 do Row(100 + 56*I);
  Row(380);

  RowLabel(100, 'Install for', 'For this Windows account only');
  Box(580, 105, 92, 26, 6, KeyLine);
  CaptionAt(580, 118, 92, 12, Muted, UI, 'Just me');

  RowLabel(156, 'Location', 'Where the app files live');
  Dir := WizardForm.DirEdit.Text;
  Art.Font.Name := Mono;
  Art.Font.Height := -ScaleY(11);
  Art.Brush.Style := bsClear;
  if Art.TextWidth(Dir) > ScaleX(430) then begin
    while Art.TextWidth(Dir) > ScaleX(400) do Delete(Dir, 1, 1);
    Dir := '...' + Dir;
  end;
  CaptionAt(596, 174, -1, 11, Muted, Mono, Dir);
  CaptionAt(672, 174, -1, 13, Ink, UI, 'Change');
  Box(616, 181, 56, 1, 0, Quiet);
  Action(ChangeDir, 46, 156, 630, 50, 'Change location');

  RowLabel(212, 'Shortcut', 'Change it later in Ansa settings');
  Keycap(560, 219, 38, 22, 'Ctrl');
  CaptionAt(600, 230, 6, 12, Quiet, UI, '+');
  Keycap(608, 219, 64, 22, 'Space');

  Toggle(268, Startup, 'Start at sign-in',
    'Waits in the background after you sign in', 'startup');
  Toggle(324, Desktop, 'Desktop shortcut', '', 'desktopicon');

  InstallAction(392, 46, 'Install');
  CaptionAt(48, 452, 0, 12, Quiet, UI,
    'The shortcut, startup and desktop options can be changed later in Ansa.');
  CaptionAt(672, 452, -1, 12, Quiet, Mono, 'v{#AppVersion}');
end;

procedure DrawMeter;
var
  I, Color, Pitch: Integer;
  Status: String;
begin
  Box(40, 118, 640, 222, 0, Paper);
  CaptionAt(48, 165, 0, 84, Ink, Bold, IntToStr(Percent)+'%');
  // 36 segments across the content column, so the bar ends with the footer.
  Pitch := (624 - 14) div 35;
  for I := 0 to 35 do begin
    Color := Line;
    if (I+1)*100 <= Percent*36 then Color := Ink;
    Box(48 + I*Pitch, 250, 14, 14, 2, Color);
  end;
  Status := WizardForm.StatusLabel.Caption;
  if Status = '' then Status := 'preparing';
  CaptionAt(48, 292, 0, 20, Quiet, Mark, '>>');
  CaptionAt(74, 292, 0, 13, Muted, Mono, Status);
  Progress.Refresh;
end;

procedure DrawFinish;
begin
  CaptionAt(48, 92, 0, 13, Muted, UI, 'Installed. One last thing '+#8212);
  CaptionAt(48, 132, 0, 42, Ink, Bold, 'Press it now.');
  Keycap(48, 200, 92, 64, 'Ctrl');
  CaptionAt(144, 232, 28, 22, Quiet, UI, '+');
  Keycap(176, 200, 180, 64, 'Space');
  Action(Primary, 44, 196, 316, 72, 'Open Ansa');
  CaptionAt(48, 284, 0, 13, Muted, UI,
    'Ansa opens over whatever you are doing. Press the shortcut again to hide it.');
  CaptionAt(48, 306, 0, 13, Quiet, UI,
    'You can change the shortcut later in Ansa settings.');
  CaptionAt(24, 452, 0, 12, Quiet, UI,
    'Installed for your account '+#183+' in the Start menu');
  CaptionAt(696, 452, -1, 12, Muted, UI, 'Close without opening');
  Action(GoBack, 547, 437, 155, 30, 'Close without opening');
end;

// Inno drops the file into {tmp} for this run; the native license page is
// skipped, so the custom reader loads the text itself.
procedure LoadLicense;
var
  List: TStringList;
begin
  ExtractTemporaryFile('LICENSE');
  List := TStringList.Create;
  try
    List.LoadFromFile(ExpandConstant('{tmp}\LICENSE'));
    Reader.Text := List.Text;
  finally
    List.Free;
  end;
end;

procedure Draw;
var
  I: Integer;
begin
  for I := Primary to Dismiss do Buttons[I].Hide;
  Reader.Visible := Page = License;
  Box(0, 0, 720, 476, 0, Paper);
  CaptionAt(24, 22, 0, 15, Quiet, Bold, 'ansa');
  CaptionAt(646, 22, 32, 17, Quiet, UI, #8211);
  CaptionAt(678, 22, 32, 17, Quiet, UI, #215);
  Action(Minimize, 646, 5, 32, 34, 'Minimize');
  Action(Dismiss, 678, 5, 32, 34, 'Close');
  case Page of
    Installing: begin
      CaptionAt(48, 452, 0, 12, Quiet, UI, 'You can keep working while Ansa installs.');
      DrawMeter;
    end;
    Done: DrawFinish;
    Home: DrawHome;
    Options: DrawOptions;
    License: PageTitle(56, 74, 'Apache 2.0 license');
  end;
  if Page = Home then
    CaptionAt(48, 452, 0, 12, Quiet, UI,
      'Installing means you accept the Apache 2.0 license.');
  if (Page = Options) or (Page = License) then begin
    CaptionAt(26, 74, 0, 18, Quiet, UI, #8592);
    Action(GoBack, 20, 56, 26, 36, 'Back');
  end;
  if Page = License then begin
    if Reader.Text = '' then LoadLicense;
    Box(46, 96, 628, 326, 8, Line);
    CaptionAt(48, 452, 0, 12, Quiet, UI, 'Esc goes back to the previous step.');
    WizardForm.ActiveControl := Reader;
  end;
  if Buttons[Primary].Visible then WizardForm.ActiveControl := Buttons[Primary];
  Progress.Refresh;
end;

procedure Flip(Task: String);
begin
  if WizardIsTaskSelected(Task) then WizardSelectTasks('!'+Task)
  else WizardSelectTasks(Task);
end;

procedure Activate(Sender: TObject);
begin
  if (Page = Done) and (TComponent(Sender).Tag <> Minimize) then begin
    WizardForm.RunList.Checked[0] := TComponent(Sender).Tag = Primary;
    Advance(WizardForm.NextButton);
    exit;
  end;
  case TComponent(Sender).Tag of
    Primary: begin
      Advance(WizardForm.NextButton);
      exit;
    end;
    Customize: Page := Options;
    ReadLicense: begin
      Previous := Page;
      Page := License;
    end;
    GoBack: if Page = License then Page := Previous else Page := Home;
    ChangeDir: WizardForm.DirBrowseButton.OnClick(WizardForm.DirBrowseButton);
    Startup: Flip('startup');
    Desktop: Flip('desktopicon');
    Minimize: begin
      SendMessage(WizardForm.Handle, $112, $F020, 0);
      exit;
    end;
    Dismiss: begin
      if (Page = Options) or (Page = License) then begin
        Page := Home;
        Draw;
      end;
      WizardForm.Close;
      exit;
    end;
  end;
  Draw;
end;

function ShouldSkipPage(PageID: Integer): Boolean;
begin
  Result := not WizardSilent and
    ((PageID = wpLicense) or (PageID = wpInfoBefore) or (PageID = wpSelectDir));
end;

// Arrows move between actions the way arrows move between the app's own rows.
procedure MoveFocus(Step: Integer);
var
  I, At, Seen, Count: Integer;
begin
  At := -1;
  Count := 0;
  for I := Primary to Dismiss do
    if Buttons[I].Visible then begin
      Inc(Count);
      if Buttons[I].Focused then At := Count - 1;
    end;
  if Count = 0 then exit;
  if At < 0 then At := 0
  else At := (At + Step + Count) mod Count;
  Seen := 0;
  for I := Primary to Dismiss do
    if Buttons[I].Visible then begin
      if Seen = At then begin
        WizardForm.ActiveControl := Buttons[I];
        exit;
      end;
      Inc(Seen);
    end;
end;

// Inno routes Enter to the default button before the form's key handler.
procedure DefaultAction(Sender: TObject);
var
  I: Integer;
begin
  if Surface.Visible then begin
    for I := Primary to Dismiss do
      if Buttons[I].Focused then begin
        Activate(Buttons[I]);
        exit;
      end;
    if Page = License then exit;
  end;
  Advance(Sender);
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  if WizardSilent then exit;
  if (CurPageID = wpSelectTasks) and (Page <> Home) then begin
    Cancel := False;
    Activate(Buttons[GoBack]);
  end;
end;

procedure Keys(Sender: TObject; var Key: Word; Shift: TShiftState);
var
  I: Integer;
begin
  if not Surface.Visible then exit;
  if (Page = Done) and (Key = 32) and (ssCtrl in Shift) then begin
    Key := 0;
    Activate(Buttons[Primary]);
  end else if (Key = 27) and ((Page = License) or (Page = Options)) then begin
    Key := 0;
    Activate(Buttons[GoBack]);
  end else if (Key = 27) and (Page = Home) then begin
    Key := 0;
    WizardForm.Close;
  end else if (Key = 37) or (Key = 38) then begin
    Key := 0;
    MoveFocus(-1);
  end else if (Key = 39) or (Key = 40) then begin
    Key := 0;
    MoveFocus(1);
  end else if (Key = 13) or (Key = 32) then begin
    for I := Primary to Dismiss do
      if Buttons[I].Focused then begin
        Key := 0;
        Activate(Buttons[I]);
        exit;
      end;
    if Page = License then Key := 0;
  end;
end;

procedure CurPageChanged(CurPageID: Integer);
begin
  if WizardSilent then exit;
  // Keep native controls for file-in-use, restart and other exceptional pages.
  case CurPageID of
    wpSelectTasks: Page := Home;
    wpInstalling: Page := Installing;
    wpFinished: Page := Done;
  end;
  Surface.Visible := (CurPageID = wpSelectTasks) or (CurPageID = wpInstalling) or
    ((CurPageID = wpFinished) and WizardForm.RunList.Visible and
      (WizardForm.RunList.Items.Count = 1));
  WizardForm.TasksList.TabStop := not Surface.Visible;
  WizardForm.RunList.TabStop := not Surface.Visible;
  WizardForm.NextButton.TabStop := not Surface.Visible;
  WizardForm.BackButton.TabStop := not Surface.Visible;
  WizardForm.CancelButton.TabStop := not Surface.Visible;
  // Escape is handled by Keys while the custom surface is up; leaving the
  // button's Cancel flag set made one Escape both go back and ask to exit.
  WizardForm.CancelButton.Cancel := not Surface.Visible;
  if Surface.Visible then begin
    Surface.BringToFront;
    Draw;
  end;
end;

procedure CurInstallProgressChanged(CurProgress, MaxProgress: Integer);
var
  Value: Integer;
begin
  if WizardSilent or (Page <> Installing) or (MaxProgress <= 0) then exit;
  Value := (Int64(CurProgress)*100) div MaxProgress;
  if Value <> Percent then begin
    Percent := Value;
    DrawMeter;
  end;
end;

procedure InitializeWizard;
var
  I: Integer;
begin
  if WizardSilent then exit;
  LoadFace(0, 'Geist-Regular.ttf');
  LoadFace(1, 'Geist-SemiBold.ttf');
  LoadFace(2, 'GeistMono-Regular.ttf');
  LoadFace(3, 'Micro5-Regular.ttf');
  WizardForm.Font.Name := UI;
  WizardForm.BorderStyle := bsNone;
  WizardForm.ClientWidth := ScaleX(720);
  WizardForm.ClientHeight := ScaleY(476);
  RoundWizard;
  WizardForm.KeyPreview := True;
  WizardForm.OnKeyDown := @Keys;
  Advance := WizardForm.NextButton.OnClick;
  WizardForm.NextButton.OnClick := @DefaultAction;
  Surface := TPanel.Create(WizardForm);
  Surface.Parent := WizardForm;
  Surface.BevelOuter := bvNone;
  Surface.Color := Paper;
  Surface.Align := alClient;
  Progress := TBitmapImage.Create(Surface);
  Progress.Parent := Surface;
  Progress.Bitmap.Width := WizardForm.ClientWidth;
  Progress.Bitmap.Height := WizardForm.ClientHeight;
  Progress.Align := alClient;
  Art := Progress.Bitmap.Canvas;
  for I := Primary to Dismiss do begin
    Buttons[I] := TPanel.Create(Surface);
    Buttons[I].Parent := Surface;
    Buttons[I].BevelOuter := bvNone;
    Buttons[I].TabStop := True;
    Buttons[I].Tag := I;
    Buttons[I].OnEnter := @PaintButton;
    Buttons[I].OnExit := @PaintButton;
    Faces[I] := TBitmapImage.Create(Buttons[I]);
    Faces[I].Parent := Buttons[I];
    Faces[I].Align := alClient;
    Faces[I].Tag := I;
    Faces[I].Cursor := crHand;
    Faces[I].OnClick := @Activate;
  end;
  Reader := TMemo.Create(Surface);
  Reader.Parent := Surface;
  Reader.SetBounds(ScaleX(48), ScaleY(100), ScaleX(624), ScaleY(318));
  Reader.BorderStyle := bsNone;
  Reader.Color := $171717;
  Reader.Font.Name := Mono;
  Reader.Font.Size := 9;
  Reader.Font.Color := Muted;
  Reader.ScrollBars := ssVertical;
  Reader.ReadOnly := True;
end;
