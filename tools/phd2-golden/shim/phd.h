// SkyCtl's stand-in for PHD2's precompiled header (MIT, SkyCtl's own code).
// It lets PHD2's guide-algorithm sources compile unmodified without wxWidgets:
// an in-memory profile, a captured Debug log and empty GUI stubs.
#ifndef SHIM_PHD_H
#define SHIM_PHD_H

#include <algorithm>
#include <cassert>
#include <cmath>
#include <complex>
#include <cstdarg>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <deque>
#include <ctime>
#include <map>
#include <string>
#include <vector>

#define ROUND(x) (int) floor((x) + 0.5) // PHD2's phd.h
#define POSSIBLY_UNUSED(x) (void) (x)
#define WXUNUSED(x) x
#ifndef M_PI
#define M_PI 3.14159265358979323846

// The Guiding Assistant window around GetMinMoveRecs (PHD2's guiding_assistant.cpp members of the same names).
class GuidingAsstWin
{
public:
    DescriptiveStats m_hpfDecStats;
    AxisStats m_decAxisStats;
    bool origMultistarMode = false;
    void GetMinMoveRecs(double& RecRA, double& RecDec);
};

#endif
#define _(s) wxString(s)
#define _T(s) s
#define wxEmptyString wxString()

// ---- strings ----
class wxString : public std::string
{
public:
    wxString() { }
    wxString(const char *s) : std::string(s) { }
    wxString(const std::string& s) : std::string(s) { }
    const char *c_str() const { return std::string::c_str(); }
    wxString& Append(const wxString& s) { std::string::append(s); return *this; }
    bool IsEmpty() const { return empty(); }
    template<typename... A> static wxString Format(const char *fmt, A... a);
    template<typename... A> static wxString Format(const wxString& fmt, A... a) { return Format(fmt.c_str(), a...); }
};
inline const char *shim_arg(const std::string& s) { return s.c_str(); }
inline const char *shim_arg(const wxString& s) { return s.c_str(); }
inline const char *shim_arg(const char *s) { return s; }
template<typename T> inline T shim_arg(T v) { return v; }
template<typename... A> wxString wxString::Format(const char *fmt, A... a)
{
    char buf[4096];
    snprintf(buf, sizeof buf, fmt, shim_arg(a)...);
    return wxString(buf);
}
inline wxString operator+(const char *a, const wxString& b) { return wxString(std::string(a) + b); }
inline wxString operator+(const wxString& a, const wxString& b) { return wxString(std::string(a) + std::string(b)); }
inline wxString operator+(const wxString& a, const char *b) { return wxString(std::string(a) + b); }
class wxArrayString : public std::vector<wxString> { };
// wxWidgets' array of doubles, the few calls PHD2 makes
class ArrayOfDbl : public std::vector<double>
{
public:
    void Empty() { clear(); }
    void Clear() { clear(); }
    size_t GetCount() const { return size(); }
    void Add(double v) { push_back(v); }
    void RemoveAt(size_t i) { erase(begin() + i); }
    double Item(size_t i) const { return (*this)[i]; }
};
template<typename T> T wxMax(T a, T b) { return a > b ? a : b; }
template<typename T> T wxMin(T a, T b) { return a < b ? a : b; }
template<typename T> T wxClip(T v, T lo, T hi) { return v < lo ? lo : (v > hi ? hi : v); }

// ---- the clock: PHD2 reads wxDateTime::GetTimeNow(); a test sets it ----
extern time_t g_shim_now;
struct wxDateTime { static time_t GetTimeNow() { return g_shim_now; } };

// ---- the Debug log, captured ----
struct DebugLog
{
    std::string text;
    bool capture = false;
    void Write(const wxString& s) { if (capture) text += s; }
    void Write(const char *s) { if (capture) text += s; }
    wxString AddLine(const wxString& s) { Write(s + "\n"); return s; }
};
extern DebugLog Debug;

// ---- errors ----
#define TOSTRING_HELPER(x) #x
#define TOSTRING(x) TOSTRING_HELPER(x)
#define THROW_INFO_BASE(intro, file, line) intro " " file ":" TOSTRING(line)
#define LOG_INFO(s) (Debug.AddLine(wxString(THROW_INFO_BASE("At", __FILE__, __LINE__) "->" s)))
#define THROW_INFO(s) (Debug.AddLine(wxString(THROW_INFO_BASE("Throw from", __FILE__, __LINE__) "->" s)))
#define ERROR_INFO(s) (Debug.AddLine(wxString(THROW_INFO_BASE("Error thrown from", __FILE__, __LINE__) "->" s)))

// ---- the profile: an in-memory key/value store ----
struct ProfileStore
{
    std::map<std::string, double> d;
    std::map<std::string, long> i;
    std::map<std::string, bool> b;
    double GetDouble(const wxString& k, double def) { auto it = d.find(k); return it == d.end() ? def : it->second; }
    void SetDouble(const wxString& k, double v) { d[k] = v; }
    long GetLong(const wxString& k, long def) { auto it = i.find(k); return it == i.end() ? def : it->second; }
    int GetInt(const wxString& k, int def) { return (int) GetLong(k, def); }
    void SetInt(const wxString& k, long v) { i[k] = v; }
    bool GetBoolean(const wxString& k, bool def) { auto it = b.find(k); return it == b.end() ? def : it->second; }
    void SetBoolean(const wxString& k, bool v) { b[k] = v; }
    void DeleteGroup(const wxString& g)
    {
        // a group is a key prefix
        for (auto *m : { (void *) 0 }) (void) m;
        for (auto it = d.begin(); it != d.end();) it = it->first.compare(0, g.size(), g) == 0 ? d.erase(it) : std::next(it);
        for (auto it = i.begin(); it != i.end();) it = it->first.compare(0, g.size(), g) == 0 ? i.erase(it) : std::next(it);
        for (auto it = b.begin(); it != b.end();) it = it->first.compare(0, g.size(), g) == 0 ? b.erase(it) : std::next(it);
    }
};
struct ConfigStub { ProfileStore Profile; ProfileStore Global; int GetCurrentProfileId() const { return 1; } };
extern ConfigStub *pConfig;

// ---- GUI stubs: nothing here is ever used, it only has to compile ----
enum { wxICON_INFORMATION = 1, wxID_ANY = -1, wxSP_ARROW_KEYS = 1, wxALIGN_RIGHT = 2, wxEVT_COMMAND_SPINCTRL_UPDATED = 1,
       wxEVT_COMMAND_SPINCTRLDOUBLE_UPDATED = 2, wxEVT_COMMAND_CHECKBOX_CLICKED = 3 };
struct wxPoint { int x, y; wxPoint(int x_ = 0, int y_ = 0) : x(x_), y(y_) { } };
struct wxSize { int w, h; wxSize(int w_ = 0, int h_ = 0) : w(w_), h(h_) { }
    int GetWidth() const { return w; } int GetHeight() const { return h; } int GetX() const { return w; } int GetY() const { return h; } };
extern wxPoint wxDefaultPosition;
struct wxSpinEvent { };
struct wxSpinDoubleEvent { };
struct wxCommandEvent { };
struct wxWindow { };
struct wxControl : wxWindow
{
    void Enable(bool = true) { }
    bool IsEnabled() const { return true; }
    void SetToolTip(const wxString&) { }
    template<typename... A> void Bind(A...) { }
};
struct wxSpinCtrl : wxControl { int GetValue() const { return 0; } void SetValue(int) { } };
struct wxSpinCtrlDouble : wxControl { double GetValue() const { return 0; } void SetValue(double) { } void SetDigits(int) { } };
struct wxCheckBox : wxControl { template<typename... A> wxCheckBox(A...) { } bool GetValue() const { return false; } void SetValue(bool) { } };
struct wxChoice : wxControl { int GetSelection() const { return 0; } void SetSelection(int) { } };
struct wxStaticText : wxControl { template<typename... A> wxStaticText(A...) { } };
struct wxFlexGridSizer { };
struct ConfigDialogPane
{
    ConfigDialogPane(const wxString&, wxWindow *) { }
    virtual ~ConfigDialogPane() { }
    virtual void LoadValues() { }
    virtual void UnloadValues() { }
    virtual void OnImageScaleChange() { }
    virtual void EnableDecControls(bool) { }
    template<typename... A> void DoAdd(A...) { }
    template<typename... A> void Add(A...) { }
};
struct GraphControlPane : wxWindow
{
    GraphControlPane(wxWindow *, const wxString&) { }
    virtual ~GraphControlPane() { }
    virtual void EnableDecControls(bool) { }
    template<typename... A> void DoAdd(A...) { }
};
inline int StringWidth(const wxString&) { return 0; }

class Mount;
enum GUIDE_ALGORITHM
{
    GUIDE_ALGORITHM_NONE = -1,
    GUIDE_ALGORITHM_IDENTITY,
    GUIDE_ALGORITHM_HYSTERESIS,
    GUIDE_ALGORITHM_LOWPASS,
    GUIDE_ALGORITHM_LOWPASS2,
    GUIDE_ALGORITHM_RESIST_SWITCH,
    GUIDE_ALGORITHM_GAUSSIAN_PROCESS,
    GUIDE_ALGORITHM_ZFILTER,
};

#include "guide_algorithm.h"
#include "guiding_stats.h"
#include "zfilterfactory.h"
#include "guide_algorithm_identity.h"
#include "guide_algorithm_hysteresis.h"
#include "guide_algorithm_lowpass.h"
#include "guide_algorithm_lowpass2.h"
#include "guide_algorithm_resistswitch.h"
#include "guide_algorithm_zfilter.h"

// ---- the mount and the frame ----
enum DEC_GUIDE_MODE { DEC_NONE, DEC_AUTO, DEC_NORTH, DEC_SOUTH };
#define CALIBRATION_RATE_UNCALIBRATED 123e4
struct wxRealPoint { double x, y; };
#include "ext_point.inc"            // PHD2 point.h: PHD_Point
#include "ext_mountdirection.inc"   // PHD2 mount.h: GUIDE_DIRECTION
#include "ext_mountstructs.inc"     // PHD2 mount.h: PierSide, GuideParity, Calibration, CalibrationDetails
#include "ext_mountmoveopts.inc"    // PHD2 mount.h: the move option bits
#include "ext_moveresultinfo.inc"   // PHD2 mount.h: MoveResultInfo
#include "ext_guideroffset.inc"     // PHD2 guider.h: GuiderOffset
class Mount;
#include "ext_guidestepinfo.inc"    // PHD2 guidinglog.h: GuideStepInfo
inline const char *DirectionChar(GUIDE_DIRECTION d) { return d == NORTH ? "N" : d == SOUTH ? "S" : d == EAST ? "E" : d == WEST ? "W" : "-"; }
typedef void (*AlertCallback)(intptr_t);
class BacklashComp { public: void TrackBLCResults(unsigned int, double) { } void ApplyBacklashComp(unsigned int, double, int *) { } };
class GuideAlgorithm;
// What PHD2's Mount needs around MoveOffset and the transforms (SkyCtl's declaration; PHD2's member functions are extracts).
class Mount
{
public:
#include "ext_moveresultenum.inc"   // PHD2 mount.h: MOVE_RESULT
    Calibration m_cal;
    double m_xRate = 0.0;
    double m_yAngleError = 0.0;
    bool m_guidingEnabled = true;
    bool m_calibrated = false;
    bool hpEncoders = false;
    GuideAlgorithm *m_pXGuideAlgorithm = nullptr;
    GuideAlgorithm *m_pYGuideAlgorithm = nullptr;
    BacklashComp *m_backlashComp = nullptr;
    GuideStepInfo m_lastStep;
    virtual ~Mount() { }
    wxString GetMountClassName() const { return "Mount"; }
    bool IsCalibrated() const { return m_calibrated; }
    virtual bool HasHPEncoders() const { return hpEncoders; }
    wxPoint GetAoPos() const { return wxPoint(); }
    virtual MOVE_RESULT MoveAxis(GUIDE_DIRECTION, int, unsigned int, MoveResultInfo *) { return MOVE_ERROR; }
    MOVE_RESULT MoveOffset(GuiderOffset *ofs, unsigned int moveOptions);
    bool TransformCameraCoordinatesToMountCoordinates(const PHD_Point& cameraVectorEndpoint, PHD_Point& mountVectorEndpoint,
                                                      bool logged = false);
    bool TransformMountCoordinatesToCameraCoordinates(const PHD_Point& mountVectorEndpoint, PHD_Point& cameraVectorEndpoint,
                                                      bool logged = false);
};
extern Mount *pMount;
// What PHD2's Scope::SanityCheckCalibration, MoveAxis and AlertLimitReached need around them; the test hooks are ours.
class Scope : public Mount
{
public:
    static const double DEC_COMP_LIMIT;
    CalibrationIssueType m_lastCalibrationIssue = CI_None;
    Calibration testNewCal;
    CalibrationDetails testNewDetails;
    bool decComp = true;
    // MoveAxis state (PHD2's scope.h members of the same names)
    int m_maxRaDuration = 2500;
    int m_maxDecDuration = 2500;
    DEC_GUIDE_MODE m_decGuideMode = DEC_AUTO;
    time_t m_limitReachedDeferralTime = 0;
    GUIDE_DIRECTION m_raLimitReachedDirection = NONE;
    int m_raLimitReachedCount = 0;
    GUIDE_DIRECTION m_decLimitReachedDirection = NONE;
    int m_decLimitReachedCount = 0;
    bool canPulseGuide = true;
    Scope() { m_limitReachedDeferralTime = wxDateTime::GetTimeNow(); }
    DEC_GUIDE_MODE GetDecGuideMode() const { return m_decGuideMode; }
    bool CanPulseGuide() const { return canPulseGuide; }
    virtual MOVE_RESULT Guide(GUIDE_DIRECTION, int) { return MOVE_OK; }
    void GetLastCalibration(Calibration *c) { *c = testNewCal; }
    void LoadCalibrationDetails(CalibrationDetails *d) { *d = testNewDetails; }
    void FlagCalibrationIssue(const CalibrationDetails&, CalibrationIssueType) { }
    bool DecCompensationEnabled() { return decComp; }
    void SanityCheckCalibration(const Calibration& oldCal, const CalibrationDetails& oldDetails);
    void DeferPulseLimitAlertCheck();
    void AlertLimitReached(int duration, GuideAxis axis);
    MOVE_RESULT MoveAxis(GUIDE_DIRECTION direction, int duration, unsigned int moveOptions, MoveResultInfo *moveResult) override;
};
inline wxString CalibrationWarningKey(CalibrationIssueType t) { return wxString::Format("/Confirm/CalWarning%d", (int) t); }
inline void ShowCalibrationIssues(intptr_t) { }
inline Scope *TheScope() { return nullptr; }
struct AdvancedDialogStub { int focal = 0; double pixel = 0; int bin = 1;
    int GetFocalLength() const { return focal; } double GetPixelSize() const { return pixel; } int GetBinning() const { return bin; } };
struct CameraStub { int bin = 1; double pixel = 0; int GetBinning() const { return bin; } double GetCameraPixelSize() const { return pixel; } };
extern CameraStub *pCamera;
// MyFrame::GetPixelScale and GetCameraPixelScale are verbatim extracts (below); the rest of the frame is a stand-in.
struct MyFrame
{
    int m_focalLength = 0;
    static double GetPixelScale(double pixelSizeMicrons, int focalLengthMm, int binning);
    double GetCameraPixelScale() const;
};
struct Star : PHD_Point { double Mass = 0, SNR = 0, HFD = 0; int GetError() const { return 0; } };
struct GuiderStub { Star star; const Star& PrimaryStar() const { return star; } };
struct FrameStub : MyFrame
{
    int& focalLength = m_focalLength;
    AdvancedDialogStub *pAdvancedDialog = new AdvancedDialogStub();
    GuiderStub *pGuider = new GuiderStub();
    int m_frameCounter = 0;
    std::vector<std::pair<std::string, std::string> > alerts; // SuppressibleAlert(key, message), in order
    int GetFocalLength() const { return m_focalLength; }
    double TimeSinceGuidingStarted() const { return 0.0; }
    double CurrentGuideError() const { return 0.0; }
    template<typename... A> wxSpinCtrl *MakeSpinCtrl(A...) { return new wxSpinCtrl(); }
    template<typename... A> wxSpinCtrlDouble *MakeSpinCtrlDouble(A...) { return new wxSpinCtrlDouble(); }
    template<typename... A> void NotifyGuidingParam(A...) { }
    template<typename... A> void Alert(A...) { }
    void SuppressibleAlert(const wxString& key, const wxString& msg, void (*)(intptr_t), intptr_t, bool, int)
    {
        alerts.push_back(std::make_pair(std::string(key), std::string(msg)));
    }
};
extern FrameStub *pFrame;

// The guider around MoveLockPosition (PHD2's guider.h members of the same names; SetLockPosition is simplified to the store).
struct usImageStub { wxSize Size; };
typedef usImageStub usImage;
class Guider
{
public:
    PHD_Point m_lockPosition;
    PHD_Point m_ditherRecenterStep;
    wxPoint m_ditherRecenterDir;
    PHD_Point m_ditherRecenterRemaining;
    double m_avgDistance = 0, m_avgDistanceLong = 0, m_avgDistanceRA = 0, m_avgDistanceLongRA = 0;
    bool m_fastRecenterEnabled = false;
    usImageStub image;
    virtual ~Guider() { }
    const usImageStub *CurrentImage() const { return &image; }
    bool IsFastRecenterEnabled() const;
    virtual int GetMaxMovePixels() const = 0;
    virtual bool IsValidLockPosition(const PHD_Point& pt) = 0;
    bool SetLockPosition(const PHD_Point& p) { m_lockPosition = p; return false; }
    bool MoveLockPosition(const PHD_Point& mountDeltaArg);
};
class GuiderMultiStar : public Guider
{
public:
    int m_searchRegion = 15;
    int GetMaxMovePixels() const override;
    bool IsValidLockPosition(const PHD_Point& pt) override;
};

// MyFrame::GetPixelScale, verbatim from PHD2's myframe.h (an extract)
#include "ext_pixscale.inc"
#include "ext_degrad.inc"   // PHD2's norm, norm_angle, degrees, radians (image_math.h)


// The Guiding Assistant window around GetMinMoveRecs (PHD2's guiding_assistant.cpp members of the same names).
class GuidingAsstWin
{
public:
    DescriptiveStats m_hpfDecStats;
    AxisStats m_decAxisStats;
    bool origMultistarMode = false;
    void GetMinMoveRecs(double& RecRA, double& RecDec);
};

#endif
