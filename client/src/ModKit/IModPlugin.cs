using System.Collections.Generic;

namespace ModKit
{
    /// <summary>Giao diện chuẩn cho mọi module tool/mod chạy trên nền NRO v250.</summary>
    public interface IModPlugin
    {
        string Name { get; }
        void OnInit(Win32Host host);
        void OnTick(int frameTick, long nowMs);
        void OnDrawHud(mGraphics g);
        bool OnChatCommand(string text);
        void OnDialog(string text);
        void OnServerInfo(string text);
        void OnCharChat(Char speaker, string text);
        void OnChatPopup(string text);
        void OnClientInput(string title, TField[] fields);
        void OnCaptchaImage(byte[] pngBytes, string challenge);
        void OnCaptchaExploded();
        void OnDisconnected(bool isMainSession);
        void OnMapLoaded(int mapId, int zoneId);
        void OnZoneListReceived();
        void OnPauseChanged(bool paused);
        void OnIpcCommand(string type, Dictionary<string, string> fields);
        void OnShutdown();
    }

    /// <summary>Lớp nền mặc định để plugin chỉ cần override đúng hook cần dùng.</summary>
    public abstract class ModPluginBase : IModPlugin
    {
        public abstract string Name { get; }
        public virtual void OnInit(Win32Host host) { }
        public virtual void OnTick(int frameTick, long nowMs) { }
        public virtual void OnDrawHud(mGraphics g) { }
        public virtual bool OnChatCommand(string text) => false;
        public virtual void OnDialog(string text) { }
        public virtual void OnServerInfo(string text) { }
        public virtual void OnCharChat(Char speaker, string text) { }
        public virtual void OnChatPopup(string text) { }
        public virtual void OnClientInput(string title, TField[] fields) { }
        public virtual void OnCaptchaImage(byte[] pngBytes, string challenge) { }
        public virtual void OnCaptchaExploded() { }
        public virtual void OnDisconnected(bool isMainSession) { }
        public virtual void OnMapLoaded(int mapId, int zoneId) { }
        public virtual void OnZoneListReceived() { }
        public virtual void OnPauseChanged(bool paused) { }
        public virtual void OnIpcCommand(string type, Dictionary<string, string> fields) { }
        public virtual void OnShutdown() { }
    }
}
