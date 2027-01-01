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
#include <map>
#include <string>
#include <vector>

#define POSSIBLY_UNUSED(x) (void) (x)
#define WXUNUSED(x) x
#ifndef M_PI
#define M_PI 3.14159265358979323846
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
struct ConfigStub { ProfileStore Profile; ProfileStore Global; };
extern ConfigStub *pConfig;

// ---- GUI stubs: nothing here is ever used, it only has to compile ----
enum { wxID_ANY = -1, wxSP_ARROW_KEYS = 1, wxALIGN_RIGHT = 2, wxEVT_COMMAND_SPINCTRL_UPDATED = 1,
       wxEVT_COMMAND_SPINCTRLDOUBLE_UPDATED = 2, wxEVT_COMMAND_CHECKBOX_CLICKED = 3 };
struct wxPoint { wxPoint(int = 0, int = 0) { } };
struct wxSize { wxSize(int = 0, int = 0) { } };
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

// ---- the mount and the frame ----
enum DEC_GUIDE_MODE { DEC_NONE, DEC_AUTO, DEC_NORTH, DEC_SOUTH };
class Mount { public: wxString GetMountClassName() const { return "Mount"; } };
#define CALIBRATION_RATE_UNCALIBRATED 123e4
struct wxRealPoint { double x, y; };
#include "ext_mountstructs.inc"   // PHD2 mount.h: PierSide, GuideParity, Calibration, CalibrationDetails
typedef void (*AlertCallback)(intptr_t);
// What PHD2's Scope::SanityCheckCalibration needs around it; the test hooks are ours.
class Scope : public Mount
{
public:
    static const double DEC_COMP_LIMIT;
    CalibrationIssueType m_lastCalibrationIssue = CI_None;
    Calibration testNewCal;
    CalibrationDetails testNewDetails;
    bool decComp = true;
    DEC_GUIDE_MODE GetDecGuideMode() const { return DEC_AUTO; }
    void GetLastCalibration(Calibration *c) { *c = testNewCal; }
    void LoadCalibrationDetails(CalibrationDetails *d) { *d = testNewDetails; }
    void FlagCalibrationIssue(const CalibrationDetails&, CalibrationIssueType) { }
    bool DecCompensationEnabled() { return decComp; }
    void SanityCheckCalibration(const Calibration& oldCal, const CalibrationDetails& oldDetails);
};
inline wxString CalibrationWarningKey(CalibrationIssueType t) { return wxString::Format("/Confirm/CalWarning%d", (int) t); }
inline void ShowCalibrationIssues(intptr_t) { }
inline Scope *TheScope() { return nullptr; }
struct AdvancedDialogStub { int focal = 0; double pixel = 0; int bin = 1;
    int GetFocalLength() const { return focal; } double GetPixelSize() const { return pixel; } int GetBinning() const { return bin; } };
struct CameraStub { int bin = 1; double pixel = 0; int GetBinning() const { return bin; } double GetCameraPixelSize() const { return pixel; } };
extern CameraStub *pCamera;
struct FrameStub
{
    int focalLength = 0;
    AdvancedDialogStub *pAdvancedDialog = new AdvancedDialogStub();
    int GetFocalLength() const { return focalLength; }
    template<typename... A> wxSpinCtrl *MakeSpinCtrl(A...) { return new wxSpinCtrl(); }
    template<typename... A> wxSpinCtrlDouble *MakeSpinCtrlDouble(A...) { return new wxSpinCtrlDouble(); }
    template<typename... A> void NotifyGuidingParam(A...) { }
    template<typename... A> void Alert(A...) { }
};
extern FrameStub *pFrame;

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

// MyFrame::GetPixelScale, verbatim from PHD2's myframe.h (an extract)
struct MyFrame { static double GetPixelScale(double pixelSizeMicrons, int focalLengthMm, int binning); };
#include "ext_pixscale.inc"
#include "ext_degrad.inc"   // PHD2's norm, norm_angle, degrees, radians (image_math.h)

#endif
