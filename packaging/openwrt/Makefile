include $(TOPDIR)/rules.mk

PKG_NAME:=mata-oem-sidecar
PKG_VERSION:=0.1.0
PKG_RELEASE:=1

PKG_LICENSE:=MIT
PKG_MAINTAINER:=Remade With Rust

# Wrap, never rewrite: this package runs on upstream OpenWrt. Cross-compile
# the sidecar for the router's arch in an OpenWrt buildroot / SDK with the
# Rust feed. On-target validation (daemon binds localhost + enumerates) is
# the maker's "boots on hardware" step.

include $(INCLUDE_DIR)/package.mk

define Package/mata-oem-sidecar
  SECTION:=net
  CATEGORY:=Network
  TITLE:=MATA OEM sidecar
  URL:=https://github.com/orgs/Remade-With-Rust/repositories
endef

define Package/mata-oem-sidecar/description
  Identity and mesh connectivity for the MATA network. Keep the vendor OS.
endef

define Build/Compile
	true
endef

define Package/mata-oem-sidecar/install
	$(INSTALL_DIR) $(1)/usr/sbin
	$(INSTALL_BIN) $(PKG_BUILD_DIR)/mata-oem-sidecar $(1)/usr/sbin/mata-oem-sidecar
	$(INSTALL_DIR) $(1)/etc/init.d
	$(INSTALL_BIN) ./files/mata-oem-sidecar.init $(1)/etc/init.d/mata-oem-sidecar
endef

$(eval $(call BuildPackage,mata-oem-sidecar))
