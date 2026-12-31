// The WebView never shares the dashboard's HWND. It renders to a pair of
// buffers; the host paints the latest frame below its own UI, on its UI thread.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <shlwapi.h>
#include <wrl/client.h>
#include <new>
#include <cmath>
#include <cstdio>
// Preserve UUID attributes in the Microsoft header when building with clang/MinGW.
#if defined(__MINGW32__) && defined(__clang__)
#undef MIDL_INTERFACE
#define MIDL_INTERFACE(id) struct __declspec(uuid(id))
#undef __uuidof
#endif
#include "WebView2.h"
using Microsoft::WRL::ComPtr;
extern "C" IMAGE_DOS_HEADER __ImageBase;
namespace {
constexpr wchar_t url[]=L"https://pond.invalid/Koi.html";
constexpr UINT message=0x8051;
constexpr UINT_PTR timeoutId=0x6B6F69;
constexpr int pixels=1200000;
constexpr size_t frameBytes=4*pixels;
struct Session;
Session* current=nullptr;
void CALLBACK timeout(HWND,UINT,UINT_PTR,DWORD);

// The session token prevents old completion events from addressing a reopened view.
template<class I, class F, class A, class B>
class InvokeHandler final : public I {
    LONG refs=1;
    F fn;
public:
    explicit InvokeHandler(F f):fn(f){}
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID id,void** out) override {
        if(!out) return E_POINTER;
        *out=nullptr;
        if(id!=IID_IUnknown && id!=__uuidof(I)) return E_NOINTERFACE;
        *out=static_cast<I*>(this); AddRef(); return S_OK;
    }
    ULONG STDMETHODCALLTYPE AddRef() override {return InterlockedIncrement(&refs);}
    ULONG STDMETHODCALLTYPE Release() override {
        ULONG count=InterlockedDecrement(&refs);
        if(!count) delete this;
        return count;
    }
    HRESULT STDMETHODCALLTYPE Invoke(A a,B b) override {return fn(a,b);}
};
template<class I, class F, class A, class B>
ComPtr<I> makeHandler(F f,HRESULT (STDMETHODCALLTYPE I::*)(A,B)){
    ComPtr<I> h; h.Attach(new InvokeHandler<I,F,A,B>(f)); return h;
}
template<class I, class F> ComPtr<I> on(F f){return makeHandler<I>(f,&I::Invoke);}
unsigned long long sequence=0;
struct Session {
    HWND owner,surface=nullptr;
    unsigned long long id=++sequence;
    bool ready=false,paused=false;
    int lastW=-1,lastH=-1,width=0,height=0,front=1;
    BYTE* bytes=nullptr;
    ComPtr<ICoreWebView2SharedBuffer> buffer;
    ComPtr<ICoreWebView2Environment> env;
    ComPtr<ICoreWebView2Controller> controller;
    ComPtr<ICoreWebView2> web;
    explicit Session(HWND h):owner(h){}
    bool active() const {return current==this && IsWindow(owner);}
    void signal(int cmd) {
        if(active()) PostMessageW(owner,message,cmd,0);
    }
    void resize(){
        if(!bytes || !active()) return;
        RECT rc{};
        int w=0,h=0;
        if(GetClientRect(owner,&rc)&&IsWindowVisible(owner)&&!IsIconic(owner)&&rc.right>0&&rc.bottom>0){
            double scale=std::fmin(1.,std::fmin(std::sqrt(pixels/(double(rc.right)*rc.bottom)),
                                      4096./std::fmax(rc.right,rc.bottom)));
            w=std::fmax(1.,rc.right*scale);
            h=std::fmax(1.,rc.bottom*scale);
        }
        if(lastW==w&&lastH==h)return;
        lastW=w;lastH=h;
        if(!ready){
            if(w)SetTimer(owner,timeoutId,25000,timeout);
            else KillTimer(owner,timeoutId);
        }
        wchar_t msg[64];
        swprintf(msg,64,L"[\"resize\",%d,%d]",w,h);
        web->PostWebMessageAsJson(msg);
    }
    void input(int type,int x,int y){
        if(!ready||paused||!lastW||type<0||type>4)return;
        RECT r{};
        if(!GetClientRect(owner,&r)||r.right<=0||r.bottom<=0)return;
        wchar_t msg[128];
        swprintf(msg,128,L"[\"pointer\",%d,%d,%d,%ld,%ld]",type,x,y,r.right,r.bottom);
        web->PostWebMessageAsJson(msg);
    }
    void pause(bool value){
        paused=value;
        if(bytes)web->PostWebMessageAsJson(paused?L"[\"pause\",true]":L"[\"pause\",false]");
    }
    HRESULT connect(){
        ComPtr<ICoreWebView2Environment12> e;
        ComPtr<ICoreWebView2_17> w;
        if(buffer || FAILED(env->QueryInterface(IID_ICoreWebView2Environment12,reinterpret_cast<void**>(e.GetAddressOf()))) ||
           FAILED(web->QueryInterface(IID_ICoreWebView2_17,reinterpret_cast<void**>(w.GetAddressOf()))) ||
           FAILED(e->CreateSharedBuffer(2*frameBytes,&buffer)) || FAILED(buffer->get_Buffer(&bytes)) ||
           FAILED(w->PostSharedBufferToScript(buffer.Get(),COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_WRITE,nullptr)))return E_FAIL;
        pause(paused);
        resize();
        return S_OK;
    }
    void receive(const wchar_t* command){
        if(!wcscmp(command,L"ready")){
            if(FAILED(connect()))signal(6);
            return;
        }
        int w=0,h=0;
        if(!bytes || swscanf(command,L"frame %d %d",&w,&h)!=2 ||
           w<1||h<1||w>4096||h>4096||w*h>pixels){
            signal(6);
            return;
        }
        // The script cannot reuse the previous front buffer until this
        // callback runs. Consumers only read on the same thread, between
        // callbacks, so the two processes never write and read the same slot.
        front^=1;
        width=w;height=h;
        bool first=!ready;
        if(first){KillTimer(owner,timeoutId);ready=true;}
        signal(first?7:8);
        if(FAILED(web->PostWebMessageAsJson(L"[\"next\"]")))signal(6);
    }
    void close(){
        KillTimer(owner,timeoutId);
        if(controller)controller->Close();
        if(buffer)buffer->Close();
        web.Reset(); controller.Reset(); env.Reset();
        if(surface)DestroyWindow(surface);
    }
    HRESULT serve(ICoreWebView2WebResourceRequestedEventArgs* args) {
        ComPtr<ICoreWebView2WebResourceRequest> req;
        LPWSTR uri=nullptr;
        if(FAILED(args->get_Request(&req))||!req||FAILED(req->get_Uri(&uri)))return E_FAIL;
        bool ok=uri&&!wcscmp(uri,url);
        CoTaskMemFree(uri);
        ComPtr<IStream> stream;
        if(ok){
            HMODULE mod=reinterpret_cast<HMODULE>(&__ImageBase);
            HRSRC res=FindResourceW(mod,MAKEINTRESOURCEW(101),MAKEINTRESOURCEW(10));
            if(!res)return E_FAIL;
            auto p=static_cast<const BYTE*>(LockResource(LoadResource(mod,res)));
            if(!p)return E_FAIL;
            stream.Attach(SHCreateMemStream(p,SizeofResource(mod,res)));
            if(!stream)return E_OUTOFMEMORY;
        }
        ComPtr<ICoreWebView2WebResourceResponse> response;
        HRESULT hr=env->CreateWebResourceResponse(stream.Get(),ok?200:403,ok?L"OK":L"Forbidden",
            L"Content-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\n"
            L"Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; "
            L"img-src data:; connect-src 'none'; object-src 'none'; frame-src 'none'; base-uri 'none'\r\n",&response);
        return FAILED(hr)?hr:args->put_Response(response.Get());
    }
    HRESULT bind(ICoreWebView2Controller* ctl){
        controller=ctl;
        if(FAILED(ctl->get_CoreWebView2(&web))||!web)return E_FAIL;
        ComPtr<ICoreWebView2Settings> settings;
        if(FAILED(web->get_Settings(&settings)))return E_FAIL;
        settings->put_AreHostObjectsAllowed(FALSE);
        settings->put_AreDevToolsEnabled(FALSE);
        settings->put_IsStatusBarEnabled(FALSE);
        settings->put_IsZoomControlEnabled(FALSE);
        settings->put_AreDefaultContextMenusEnabled(FALSE);
        ComPtr<ICoreWebView2Settings3> s3;
        if(SUCCEEDED(settings->QueryInterface(IID_ICoreWebView2Settings3,reinterpret_cast<void**>(s3.GetAddressOf()))))s3->put_AreBrowserAcceleratorKeysEnabled(FALSE);
        EventRegistrationToken t{};
        const auto token=id;
        if(FAILED(web->AddWebResourceRequestedFilter(L"*",COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)) ||
           FAILED(web->add_WebResourceRequested(on<ICoreWebView2WebResourceRequestedEventHandler>(
            [token](auto*,auto* args)->HRESULT{
                if(!current||current->id!=token)return E_ABORT;
                return current->serve(args);
            }).Get(),&t)))return E_FAIL;
        if(FAILED(web->add_NavigationStarting(on<ICoreWebView2NavigationStartingEventHandler>(
            [](auto*,auto* args)->HRESULT{
                LPWSTR uri=nullptr;
                bool allow=SUCCEEDED(args->get_Uri(&uri))&&uri&&!wcscmp(uri,url);
                CoTaskMemFree(uri); return args->put_Cancel(!allow);
            }).Get(),&t)))return E_FAIL;
        web->add_NewWindowRequested(on<ICoreWebView2NewWindowRequestedEventHandler>(
            [](auto*,auto* a){return a->put_Handled(TRUE);}).Get(),&t);
        web->add_PermissionRequested(on<ICoreWebView2PermissionRequestedEventHandler>(
            [](auto*,auto* a){return a->put_State(COREWEBVIEW2_PERMISSION_STATE_DENY);}).Get(),&t);
        web->add_ProcessFailed(on<ICoreWebView2ProcessFailedEventHandler>(
            [token](auto*,auto*)->HRESULT{
                if(current&&current->id==token) current->signal(6);
                return S_OK;
            }).Get(),&t);
        if(FAILED(web->add_WebMessageReceived(on<ICoreWebView2WebMessageReceivedEventHandler>(
            [token](auto*,auto* args)->HRESULT{
                if(!current||current->id!=token)return S_OK;
                LPWSTR source=nullptr,command=nullptr;
                if(SUCCEEDED(args->get_Source(&source)) && source&&!wcscmp(url,source) &&
                   SUCCEEDED(args->TryGetWebMessageAsString(&command))&&command){
                    current->receive(command);
                }
                CoTaskMemFree(source); CoTaskMemFree(command);return S_OK;
            }).Get(),&t)))return E_FAIL;
        if(FAILED(controller->put_Bounds({0,0,64,64})) || FAILED(controller->put_IsVisible(TRUE)))return E_FAIL;
        return web->Navigate(url);
    }
};
void CALLBACK timeout(HWND h,UINT,UINT_PTR id,DWORD){
    KillTimer(h,id);
    if(current&&current->owner==h&&!current->ready)current->signal(6);
}
}
#define POND extern "C" __declspec(dllexport)
POND void WINAPI PondResize(HWND h){if(current&&current->owner==h)current->resize();}
POND const BYTE* WINAPI PondFrame(HWND h,int* w,int* height){
    if(!current||current->owner!=h||!current->ready||!w||!height)return nullptr;
    *w=current->width;*height=current->height;
    return current->bytes+current->front*frameBytes;
}
POND void WINAPI PondInput(HWND h,int type,int x,int y){
    if(current&&current->owner==h)current->input(type,x,y);
}
POND void WINAPI PondPause(HWND h,int paused){
    if(current&&current->owner==h)current->pause(paused!=0);
}
POND void WINAPI PondClose(HWND h){
    if(!current||current->owner!=h)return;
    auto old=current; current=nullptr;
    old->close(); delete old;
    InvalidateRect(h,nullptr,FALSE);
}
POND HRESULT WINAPI PondShow(HWND h,LPCWSTR profile){
    if(!IsWindow(h)||!profile||!*profile)return E_INVALIDARG;
    if(current)return current->owner==h?S_FALSE:E_UNEXPECTED;
    current=new(std::nothrow) Session(h);
    if(!current)return E_OUTOFMEMORY;
    current->surface=CreateWindowExW(WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE,L"STATIC",L"",WS_POPUP,
        0,0,64,64,nullptr,nullptr,GetModuleHandleW(nullptr),nullptr);
    if(!current->surface){PondClose(h);return E_FAIL;}
    const auto token=current->id;
    SetTimer(h,timeoutId,25000,timeout);
    HRESULT hr=CreateCoreWebView2EnvironmentWithOptions(nullptr,profile,nullptr,
        on<ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler>(
          [token](HRESULT result,ICoreWebView2Environment* env)->HRESULT{
            if(!current||current->id!=token)return S_OK;
            if(FAILED(result)||!env){current->signal(6);return S_OK;}
            current->env=env;
            HRESULT hr=env->CreateCoreWebView2Controller(current->surface,
                on<ICoreWebView2CreateCoreWebView2ControllerCompletedHandler>(
                  [token](HRESULT result,ICoreWebView2Controller* ctl)->HRESULT{
                    if(!current||current->id!=token){if(ctl)ctl->Close();return S_OK;}
                    if(FAILED(result)||!ctl||FAILED(current->bind(ctl)))current->signal(6);
                    return S_OK;
                }).Get());
            if(FAILED(hr))current->signal(6);
            return S_OK;
        }).Get());
    if(FAILED(hr))PondClose(h);
    return hr;
}
